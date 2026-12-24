//! Credentials entered directly in the host form (like Termius), stored as a
//! host-owned [`Identity`] so the Host/Identity separation still holds.
//!
//! The form picks one of four modes:
//!
//! * **Inline**: username plus password, SSH key (pasted, read from a file,
//!   or generated here), or ssh-agent. Stored as an identity with
//!   `for_host` set, or as a shared Keychain identity if the user asks.
//! * **Identity**: link an existing Keychain identity.
//! * **Ask**: no stored credentials; prompt at connect time.
//! * **Keep**: leave whatever the host already has.
//!
//! Secrets left empty while editing mean "keep the stored one", so the form
//! never needs to receive existing secrets. Key files and generated keys are
//! read or created here, so those private keys never reach the webview.
//!
//! The password for sudo ([`SudoCredentials`]) follows the same rules. One
//! typed in the form is its own host-owned identity, apart from the login's,
//! and carries the login's username: sudo asks for that user's password.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::keys;
use crate::models::{AuthMethod, Host, Identity, SudoFill};
use crate::vault::{Base, Collection, Record, Vault, VaultError};

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum HostCredentials {
    Keep,
    Ask,
    Identity {
        identity_id: Uuid,
    },
    Inline {
        username: String,
        auth: InlineAuth,
        /// When set, store as a shared Keychain identity with this label.
        #[serde(default)]
        save_to_keychain: Option<String>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InlineAuth {
    /// `None` or empty keeps the stored password.
    Password {
        password: Option<String>,
    },
    /// `None` or empty keeps the stored key. A `None` passphrase keeps the
    /// stored one too.
    PrivateKey {
        private_key: Option<String>,
        passphrase: Option<String>,
    },
    /// Read the key from a file on this computer.
    KeyFile {
        path: String,
        passphrase: Option<String>,
    },
    /// Generate a new Ed25519 key; its public half is returned.
    GenerateKey,
    /// A key from the Key Manager.
    Key {
        key_id: Uuid,
    },
    Agent,
}

/// What the host form says about the password for sudo. The password itself is kept in an identity.
#[derive(Clone, Default, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum SudoCredentials {
    /// Leave whatever the host already has.
    #[default]
    Keep,
    Off,
    /// The login's own password.
    Login,
    /// A password credential from the Keychain.
    Identity { identity_id: Uuid },
    /// A password of its own, owned by the host. `None` or empty keeps the stored one.
    Password { password: Option<String> },
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveOutcome {
    pub host: Record<Host>,
    /// Set when a key was generated, for the user to install on the server.
    pub public_key: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum HostCredError {
    #[error(transparent)]
    Vault(#[from] VaultError),
    #[error("{0}")]
    Validation(String),
}

/// An identity to write once the host is saved.
type IdentityWrite = (Uuid, Base, Identity);

fn invalid(msg: impl Into<String>) -> HostCredError {
    HostCredError::Validation(msg.into())
}

fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().filter(|v| !v.is_empty())
}

/// Check a private key decodes (with its passphrase) before storing it, so
/// typos surface in the form instead of at connect time.
fn validated_key(pem: String, passphrase: Option<String>) -> Result<AuthMethod, HostCredError> {
    keys::public_key_of(&pem, passphrase.as_deref()).map_err(|e| invalid(e.to_string()))?;
    Ok(AuthMethod::PrivateKey {
        private_key: pem,
        passphrase: passphrase.filter(|p| !p.is_empty()),
        certificate: None,
    })
}

/// Turn the form's auth into a stored [`AuthMethod`], reusing secrets from
/// `previous` where the form left them empty.
fn resolve_auth(
    auth: InlineAuth,
    previous: Option<&AuthMethod>,
    comment: &str,
) -> Result<(AuthMethod, Option<String>), HostCredError> {
    Ok(match auth {
        InlineAuth::Password { password } => match (non_empty(&password), previous) {
            (Some(p), _) => (
                AuthMethod::Password {
                    password: p.to_string(),
                },
                None,
            ),
            (None, Some(prev @ AuthMethod::Password { .. })) => (prev.clone(), None),
            (None, _) => return Err(invalid("Enter a password")),
        },
        InlineAuth::PrivateKey {
            private_key,
            passphrase,
        } => match (non_empty(&private_key), previous) {
            (Some(k), _) => (validated_key(k.to_string(), passphrase)?, None),
            (
                None,
                Some(AuthMethod::PrivateKey {
                    private_key: old_key,
                    passphrase: old_pass,
                    ..
                }),
            ) => {
                // Keep the key; a newly typed passphrase replaces the old one.
                let pass = if non_empty(&passphrase).is_some() {
                    passphrase
                } else {
                    old_pass.clone()
                };
                (validated_key(old_key.clone(), pass)?, None)
            }
            (None, _) => {
                return Err(invalid(
                    "Paste a private key, load one from a file, or generate one",
                ))
            }
        },
        InlineAuth::KeyFile { path, passphrase } => {
            let pem = std::fs::read_to_string(&path)
                .map_err(|e| invalid(format!("Could not read {path}: {e}")))?;
            (validated_key(pem, passphrase)?, None)
        }
        InlineAuth::GenerateKey => {
            let k = keys::generate_ed25519(comment).map_err(|e| invalid(e.to_string()))?;
            (
                AuthMethod::PrivateKey {
                    private_key: k.private_key,
                    passphrase: None,
                    certificate: None,
                },
                Some(k.public_key),
            )
        }
        InlineAuth::Key { key_id } => (AuthMethod::Key { key_id }, None),
        InlineAuth::Agent => (AuthMethod::Agent, None),
    })
}

/// The credentials a host points at: its login and its password for sudo, once if they are the same.
pub fn used(host: &Host) -> impl Iterator<Item = Uuid> {
    let login = host.identity_id;
    let sudo = host.sudo.as_ref().and_then(|s| s.identity_id);
    login.into_iter().chain(sudo.filter(|s| login != Some(*s)))
}

fn uses(host: &Host, identity_id: Uuid) -> bool {
    used(host).any(|iid| iid == identity_id)
}

/// Whether a host other than `host_id` uses an identity.
fn used_elsewhere(vault: &Vault, identity_id: Uuid, host_id: Uuid) -> Result<bool, VaultError> {
    Ok(vault
        .list::<Host>(Collection::Hosts)?
        .records
        .iter()
        .any(|r| r.id != host_id && r.data.as_ref().is_some_and(|d| uses(d, identity_id))))
}

/// Remove a host-owned identity, unless another host still uses it (after a
/// duplicate); then it becomes an ordinary Keychain identity instead.
fn release_owned(vault: &Vault, identity_id: Uuid, host_id: Uuid) -> Result<(), VaultError> {
    let still_used = used_elsewhere(vault, identity_id, host_id)?;
    let rec = match vault.get::<Identity>(Collection::Identities, identity_id) {
        Ok(r) => r,
        Err(VaultError::NotFound { .. }) | Err(VaultError::Deleted { .. }) => return Ok(()),
        Err(e) => return Err(e),
    };
    if still_used {
        if let Some(mut data) = rec.data {
            data.for_host = None;
            vault.put(
                Collection::Identities,
                identity_id,
                &data,
                Base::Rev(rec.rev),
            )?;
        }
        Ok(())
    } else {
        vault.delete(Collection::Identities, identity_id, Base::Rev(rec.rev))
    }
}

/// A stored identity and its revision, if it is still there.
fn stored_identity(vault: &Vault, id: Uuid) -> Option<(u64, Identity)> {
    let r = vault.get::<Identity>(Collection::Identities, id).ok()?;
    r.data.map(|d| (r.rev, d))
}

/// An identity as it will be once this save is done.
fn after_save(vault: &Vault, login_write: Option<&IdentityWrite>, id: Uuid) -> Option<Identity> {
    match login_write {
        Some((iid, _, identity)) if *iid == id => Some(identity.clone()),
        _ => stored_identity(vault, id).map(|(_, d)| d),
    }
}

/// The identity `host` logs in with, after group defaults.
fn login_identity(vault: &Vault, host: &Host) -> Result<Option<Uuid>, HostCredError> {
    let groups = crate::keymanager::load_groups(vault).map_err(|e| invalid(e.to_string()))?;
    Ok(crate::keymanager::effective(host, &groups).identity_id)
}

/// The username `host` will log in with. A separate sudo password needs one, so a host that only
/// asks at connect time is refused.
fn login_name(
    vault: &Vault,
    host: &Host,
    login_write: Option<&IdentityWrite>,
) -> Result<String, HostCredError> {
    login_identity(vault, host)?
        .and_then(|iid| after_save(vault, login_write, iid))
        .map(|i| i.username)
        .filter(|u| !u.trim().is_empty())
        .ok_or_else(|| {
            invalid(
                "A separate sudo password needs a saved username, and this host asks for one when \
                 connecting. Choose a saved login, or turn off the sudo password.",
            )
        })
}

/// A new identity holding a host's own password for sudo.
fn dedicated(host: &Host, host_id: Uuid, username: String, password: String) -> Identity {
    Identity {
        label: format!("{} (sudo)", host.label.trim()),
        username,
        auth: AuthMethod::Password { password },
        notes: String::new(),
        for_host: Some(host_id),
        totp: None,
    }
}

/// Decide `host.sudo` and the identity write that goes with it. Nothing is written here.
///
/// `previous` is what the host has now, `previous_login` the identity it logs in with now, and
/// `login_write` what this save is about to do to the login.
///
/// A stored password keeps the username it was typed for: a new login is another account, whose
/// password it is not.
fn resolve_sudo(
    vault: &Vault,
    host: &mut Host,
    host_id: Uuid,
    sudo: SudoCredentials,
    previous: Option<SudoFill>,
    previous_login: Option<Uuid>,
    login_write: Option<&IdentityWrite>,
) -> Result<Option<IdentityWrite>, HostCredError> {
    let ask = |identity_id| {
        Some(SudoFill {
            mode: "ask".into(),
            identity_id,
        })
    };
    let previous_id = previous.as_ref().and_then(|s| s.identity_id);
    match sudo {
        SudoCredentials::Keep => {
            host.sudo = previous;
            // One record for both, and this save turns the login into something else (a key, say):
            // sudo keeps the password in a record of its own.
            let shared = login_write
                .filter(|(w, _, next)| {
                    previous_id == Some(*w)
                        && previous_login == Some(*w)
                        && !matches!(next.auth, AuthMethod::Password { .. })
                })
                .and_then(|(w, _, _)| stored_identity(vault, *w));
            if let Some((_, Identity { username, auth: AuthMethod::Password { password }, .. })) = shared {
                let iid = Uuid::new_v4();
                host.sudo = ask(Some(iid));
                return Ok(Some((iid, Base::New, dedicated(host, host_id, username, password))));
            }
        }
        SudoCredentials::Off => host.sudo = None,
        SudoCredentials::Login => host.sudo = ask(None),
        SudoCredentials::Identity { identity_id } => {
            let identity = after_save(vault, login_write, identity_id)
                .ok_or_else(|| invalid("That identity no longer exists"))?;
            if !matches!(identity.auth, AuthMethod::Password { .. }) {
                return Err(invalid("Choose a password credential for sudo"));
            }
            host.sudo = ask(Some(identity_id));
        }
        SudoCredentials::Password { password } => {
            let login = login_identity(vault, host)?;
            // The separate password the host has now: its own, or on a duplicate the original's.
            let current = previous_id
                .filter(|iid| Some(*iid) != login)
                .and_then(|iid| stored_identity(vault, iid).map(|(rev, d)| (iid, rev, d)))
                .filter(|(_, _, d)| d.for_host.is_some())
                .filter(|(_, _, d)| matches!(d.auth, AuthMethod::Password { .. }));
            let Some(password) = password.filter(|p| !p.is_empty()) else {
                let (iid, _, d) = current.ok_or_else(|| invalid("Enter the sudo password"))?;
                if login_name(vault, host, login_write).is_ok_and(|user| user != d.username) {
                    return Err(invalid(format!(
                        "The saved sudo password is for {}. Enter the one for the new login.",
                        d.username
                    )));
                }
                host.sudo = ask(Some(iid));
                return Ok(None);
            };
            if password.chars().any(char::is_control) {
                return Err(invalid(
                    "The sudo password can't contain control characters, such as a line break",
                ));
            }
            let username = login_name(vault, host, login_write)?;
            let shared = match &current {
                Some((iid, _, _)) => used_elsewhere(vault, *iid, host_id)?,
                None => false,
            };
            // Written over only if no other host uses it: a password typed here is for this host alone.
            let own = current
                .filter(|(_, _, d)| d.for_host == Some(host_id))
                .filter(|_| !shared);
            let (iid, base, identity) = match own {
                Some((iid, rev, mut d)) => {
                    d.username = username;
                    d.auth = AuthMethod::Password { password };
                    (iid, Base::Rev(rev), d)
                }
                None => (
                    Uuid::new_v4(),
                    Base::New,
                    dedicated(host, host_id, username, password),
                ),
            };
            host.sudo = ask(Some(iid));
            return Ok(Some((iid, base, identity)));
        }
    }
    Ok(None)
}

/// Save `host` under `id` (new if `None`) with the chosen credentials.
/// `base` is the host revision the form was opened from; if another device
/// changed the host since, the save is merged or refused before any
/// credential is touched. The password for sudo stays as it is.
pub fn save_host_with_credentials(
    vault: &Vault,
    id: Option<Uuid>,
    base: Base,
    host: Host,
    creds: HostCredentials,
) -> Result<SaveOutcome, HostCredError> {
    save_host_with_sudo(vault, id, base, host, creds, SudoCredentials::Keep)
}

/// As [`save_host_with_credentials`], and also what the form says about the password for sudo.
pub fn save_host_with_sudo(
    vault: &Vault,
    id: Option<Uuid>,
    base: Base,
    mut host: Host,
    creds: HostCredentials,
    sudo: SudoCredentials,
) -> Result<SaveOutcome, HostCredError> {
    let host_id = id.unwrap_or_else(Uuid::new_v4);
    let base = if id.is_none() { Base::New } else { base };

    // What the host has now, and whether those identities belong to it.
    let (previous_identity, previous_sudo) = match id {
        Some(id) => match vault.get::<Host>(Collection::Hosts, id) {
            Ok(r) => r.data.map_or((None, None), |d| (d.identity_id, d.sudo)),
            Err(VaultError::NotFound { .. }) | Err(VaultError::Deleted { .. }) => (None, None),
            Err(e) => return Err(e.into()),
        },
        None => (None, None),
    };
    let owned_by_host = |iid: Uuid| {
        stored_identity(vault, iid)
            .filter(|(_, d)| d.for_host == Some(host_id))
            .map(|(rev, d)| (iid, rev, d))
    };
    let owned: Option<(Uuid, u64, Identity)> = previous_identity.and_then(owned_by_host);
    let owned_sudo: Option<Uuid> = previous_sudo
        .as_ref()
        .and_then(|s| s.identity_id)
        .and_then(owned_by_host)
        .map(|(iid, _, _)| iid);

    let mut public_key = None;
    let mut release: Option<Uuid> = None;
    // The identity write is decided now but done after the host save, so a
    // host conflict leaves the credentials untouched.
    let mut identity_write: Option<IdentityWrite> = None;

    host.identity_id = match creds {
        HostCredentials::Keep => previous_identity,
        HostCredentials::Ask => {
            release = owned.as_ref().map(|(iid, _, _)| *iid);
            None
        }
        HostCredentials::Identity { identity_id } => {
            vault
                .get::<Identity>(Collection::Identities, identity_id)
                .map_err(|_| invalid("That identity no longer exists"))?;
            release = owned
                .as_ref()
                .map(|(iid, _, _)| *iid)
                .filter(|iid| *iid != identity_id);
            Some(identity_id)
        }
        HostCredentials::Inline {
            username,
            auth,
            save_to_keychain,
        } => {
            let username = username.trim().to_string();
            if username.is_empty() {
                return Err(invalid("Enter a username"));
            }
            crate::models::check_line_text("The username", &username).map_err(invalid)?;
            let comment = format!("{username}@{}", host.label.trim());
            let (auth, pk) = resolve_auth(auth, owned.as_ref().map(|(_, _, d)| &d.auth), &comment)?;
            public_key = pk;

            match save_to_keychain
                .as_deref()
                .map(str::trim)
                .filter(|l| !l.is_empty())
            {
                Some(label) => {
                    let iid = Uuid::new_v4();
                    identity_write = Some((
                        iid,
                        Base::New,
                        Identity {
                            label: label.to_string(),
                            username,
                            auth,
                            notes: String::new(),
                            for_host: None,
                            totp: owned.as_ref().and_then(|(_, _, d)| d.totp.clone()),
                        },
                    ));
                    release = owned.as_ref().map(|(iid, _, _)| *iid);
                    Some(iid)
                }
                None => {
                    let (iid, ibase, notes) = match &owned {
                        Some((iid, rev, d)) => (*iid, Base::Rev(*rev), d.notes.clone()),
                        None => (Uuid::new_v4(), Base::New, String::new()),
                    };
                    identity_write = Some((
                        iid,
                        ibase,
                        Identity {
                            label: host.label.trim().to_string(),
                            username,
                            auth,
                            notes,
                            for_host: Some(host_id),
                            totp: owned.as_ref().and_then(|(_, _, d)| d.totp.clone()),
                        },
                    ));
                    Some(iid)
                }
            }
        }
    };

    let sudo_write = resolve_sudo(
        vault,
        &mut host,
        host_id,
        sudo,
        previous_sudo,
        previous_identity,
        identity_write.as_ref(),
    )?;

    let rec = vault.put(Collection::Hosts, host_id, &host, base)?;
    for (iid, ibase, identity) in identity_write.into_iter().chain(sudo_write) {
        vault.put(Collection::Identities, iid, &identity, ibase)?;
    }
    // Whatever the saved host (which may be a merge) still points at stays, whichever of its two it was.
    let saved = rec.data.as_ref().unwrap_or(&host);
    let mut released: Vec<Uuid> = release.into_iter().chain(owned_sudo).collect();
    released.dedup();
    for iid in released.into_iter().filter(|iid| !uses(saved, *iid)) {
        release_owned(vault, iid, host_id)?;
    }
    Ok(SaveOutcome {
        host: rec,
        public_key,
    })
}

/// What a deleted credential was to a host, for undo.
pub struct Detached {
    login: bool,
    sudo: Option<SudoFill>,
}

/// Take a deleted credential off a host. `None` if the host didn't use it.
///
/// A login is cleared, so the host asks at connect time. Sudo filling is turned off altogether:
/// without its reference it would fall back to the login password.
pub fn detach_identity(host: &mut Host, identity_id: Uuid) -> Option<Detached> {
    let login = host.identity_id == Some(identity_id);
    if login {
        host.identity_id = None;
    }
    let sudo = if host.sudo.as_ref().and_then(|s| s.identity_id) == Some(identity_id) {
        host.sudo.take()
    } else {
        None
    };
    (login || sudo.is_some()).then_some(Detached { login, sudo })
}

/// Undo [`detach_identity`], except for what has been set to something else since. True if the host changed.
pub fn reattach_identity(host: &mut Host, identity_id: Uuid, was: &Detached) -> bool {
    let login = was.login && host.identity_id.is_none();
    if login {
        host.identity_id = Some(identity_id);
    }
    let sudo = was.sudo.is_some() && host.sudo.is_none();
    if sudo {
        host.sudo = was.sudo.clone();
    }
    login || sudo
}

/// Clean up after a host is deleted: its own identities go too.
pub fn release_for_deleted_host(
    vault: &Vault,
    host: &Host,
    host_id: Uuid,
) -> Result<(), VaultError> {
    for iid in used(host) {
        match vault.get::<Identity>(Collection::Identities, iid) {
            Ok(r) if r.data.as_ref().and_then(|d| d.for_host) == Some(host_id) => {
                release_owned(vault, iid, host_id)?
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::TempDir::new().unwrap();
        let v = Vault::create(
            dir.path().join("v"),
            b"pw",
            crate::vault::testutil::opts(false),
            crate::vault::DeviceInfo::new("t"),
        )
        .unwrap()
        .0;
        (dir, v)
    }

    fn host(label: &str) -> Host {
        Host {
            label: label.into(),
            hostname: "10.0.0.1".into(),
            port: 22,
            identity_id: None,
            jump_host_id: None,
            forward_agent: false,
            agent_forward_paused: false,
            forward_x11: false,
            environment: String::new(),
            startup_command: String::new(),
            group: String::new(),
            tags: vec![],
            color: None,
            notes: String::new(),
            ..Default::default()
        }
    }

    fn inline_pw(user: &str, pw: Option<&str>) -> HostCredentials {
        HostCredentials::Inline {
            username: user.into(),
            auth: InlineAuth::Password {
                password: pw.map(str::to_string),
            },
            save_to_keychain: None,
        }
    }

    fn identity_of(v: &Vault, h: &Record<Host>) -> Identity {
        let iid = h.data.as_ref().unwrap().identity_id.unwrap();
        v.get::<Identity>(Collection::Identities, iid)
            .unwrap()
            .data
            .unwrap()
    }

    #[test]
    fn inline_password_creates_then_updates_one_owned_identity() {
        let (_d, v) = vault();
        let out = save_host_with_credentials(
            &v,
            None,
            Base::Latest,
            host("web"),
            inline_pw("root", Some("s3cret")),
        )
        .unwrap();
        let id = identity_of(&v, &out.host);
        assert_eq!(id.username, "root");
        assert_eq!(id.for_host, Some(out.host.id));
        assert_eq!(
            id.auth,
            AuthMethod::Password {
                password: "s3cret".into()
            }
        );

        // Editing with an empty password keeps it; username changes apply.
        let again = save_host_with_credentials(
            &v,
            Some(out.host.id),
            Base::Latest,
            host("web"),
            inline_pw("admin", None),
        )
        .unwrap();
        assert_eq!(
            again.host.data.as_ref().unwrap().identity_id,
            out.host.data.as_ref().unwrap().identity_id
        );
        let id = identity_of(&v, &again.host);
        assert_eq!(id.username, "admin");
        assert_eq!(
            id.auth,
            AuthMethod::Password {
                password: "s3cret".into()
            }
        );
        assert_eq!(
            v.list::<Identity>(Collection::Identities)
                .unwrap()
                .records
                .len(),
            1
        );
    }

    #[test]
    fn empty_secret_without_a_stored_one_is_rejected() {
        let (_d, v) = vault();
        let err = save_host_with_credentials(
            &v,
            None,
            Base::Latest,
            host("h"),
            inline_pw("root", Some("")),
        )
        .unwrap_err();
        assert!(err.to_string().contains("password"), "{err}");
        let err = save_host_with_credentials(
            &v,
            None,
            Base::Latest,
            host("h"),
            inline_pw(" ", Some("x")),
        )
        .unwrap_err();
        assert!(err.to_string().contains("username"), "{err}");
        // Switching an owned password identity to key auth needs a key.
        let out = save_host_with_credentials(
            &v,
            None,
            Base::Latest,
            host("h"),
            inline_pw("root", Some("x")),
        )
        .unwrap();
        let err = save_host_with_credentials(
            &v,
            Some(out.host.id),
            Base::Latest,
            host("h"),
            HostCredentials::Inline {
                username: "root".into(),
                auth: InlineAuth::PrivateKey {
                    private_key: None,
                    passphrase: None,
                },
                save_to_keychain: None,
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("private key"), "{err}");
    }

    #[test]
    fn generated_and_file_keys_are_stored_and_validated() {
        let (d, v) = vault();
        let out = save_host_with_credentials(
            &v,
            None,
            Base::Latest,
            host("db"),
            HostCredentials::Inline {
                username: "ops".into(),
                auth: InlineAuth::GenerateKey,
                save_to_keychain: None,
            },
        )
        .unwrap();
        let pk = out.public_key.clone().unwrap();
        assert!(pk.starts_with("ssh-ed25519 ") && pk.ends_with("ops@db"));
        let AuthMethod::PrivateKey { private_key, .. } = identity_of(&v, &out.host).auth else {
            panic!("expected key auth");
        };

        // Keep the stored key when the field is left empty.
        let kept = save_host_with_credentials(
            &v,
            Some(out.host.id),
            Base::Latest,
            host("db"),
            HostCredentials::Inline {
                username: "ops".into(),
                auth: InlineAuth::PrivateKey {
                    private_key: None,
                    passphrase: None,
                },
                save_to_keychain: None,
            },
        )
        .unwrap();
        assert!(
            matches!(identity_of(&v, &kept.host).auth, AuthMethod::PrivateKey { private_key: ref k, .. } if *k == private_key)
        );

        // Load from file; a garbage file is rejected with a clear error.
        let path = d.path().join("id_test");
        std::fs::write(&path, &private_key).unwrap();
        let from_file = save_host_with_credentials(
            &v,
            None,
            Base::Latest,
            host("db2"),
            HostCredentials::Inline {
                username: "ops".into(),
                auth: InlineAuth::KeyFile {
                    path: path.to_string_lossy().into(),
                    passphrase: None,
                },
                save_to_keychain: None,
            },
        )
        .unwrap();
        assert!(matches!(
            identity_of(&v, &from_file.host).auth,
            AuthMethod::PrivateKey { .. }
        ));
        std::fs::write(&path, "junk").unwrap();
        let err = save_host_with_credentials(
            &v,
            None,
            Base::Latest,
            host("db3"),
            HostCredentials::Inline {
                username: "ops".into(),
                auth: InlineAuth::KeyFile {
                    path: path.to_string_lossy().into(),
                    passphrase: None,
                },
                save_to_keychain: None,
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("private key"), "{err}");
    }

    #[test]
    fn switching_modes_releases_the_owned_identity() {
        let (_d, v) = vault();
        let shared = v
            .insert(
                Collection::Identities,
                &Identity {
                    label: "deploy".into(),
                    username: "deploy".into(),
                    auth: AuthMethod::Agent,
                    notes: String::new(),
                    for_host: None,
                    totp: None,
                },
            )
            .unwrap();
        let out = save_host_with_credentials(
            &v,
            None,
            Base::Latest,
            host("h"),
            inline_pw("root", Some("x")),
        )
        .unwrap();
        let owned = out.host.data.as_ref().unwrap().identity_id.unwrap();

        let linked = save_host_with_credentials(
            &v,
            Some(out.host.id),
            Base::Latest,
            host("h"),
            HostCredentials::Identity {
                identity_id: shared.id,
            },
        )
        .unwrap();
        assert_eq!(
            linked.host.data.as_ref().unwrap().identity_id,
            Some(shared.id)
        );
        assert!(matches!(
            v.get::<Identity>(Collection::Identities, owned),
            Err(VaultError::Deleted { .. })
        ));

        let asked = save_host_with_credentials(
            &v,
            Some(out.host.id),
            Base::Latest,
            host("h"),
            HostCredentials::Ask,
        )
        .unwrap();
        assert_eq!(asked.host.data.as_ref().unwrap().identity_id, None);
        // The shared identity is never deleted by host edits.
        assert!(v.get::<Identity>(Collection::Identities, shared.id).is_ok());

        // Keep leaves things as they are.
        let kept = save_host_with_credentials(
            &v,
            Some(out.host.id),
            Base::Latest,
            host("h"),
            HostCredentials::Keep,
        )
        .unwrap();
        assert_eq!(kept.host.data.as_ref().unwrap().identity_id, None);
    }

    #[test]
    fn save_to_keychain_makes_a_shared_identity() {
        let (_d, v) = vault();
        let out = save_host_with_credentials(
            &v,
            None,
            Base::Latest,
            host("h"),
            HostCredentials::Inline {
                username: "root".into(),
                auth: InlineAuth::Password {
                    password: Some("x".into()),
                },
                save_to_keychain: Some("Root password".into()),
            },
        )
        .unwrap();
        let id = identity_of(&v, &out.host);
        assert_eq!(id.label, "Root password");
        assert_eq!(id.for_host, None);
    }

    #[test]
    fn deleting_a_host_removes_its_own_identity_unless_shared_by_a_duplicate() {
        let (_d, v) = vault();
        let a = save_host_with_credentials(
            &v,
            None,
            Base::Latest,
            host("a"),
            inline_pw("root", Some("x")),
        )
        .unwrap();
        let iid = a.host.data.as_ref().unwrap().identity_id.unwrap();
        // A duplicate of `a` points at the same owned identity.
        let mut dup = host("a (copy)");
        dup.identity_id = Some(iid);
        let b = v.insert(Collection::Hosts, &dup).unwrap();

        release_for_deleted_host(&v, a.host.data.as_ref().unwrap(), a.host.id).unwrap();
        v.delete(Collection::Hosts, a.host.id, Base::Latest)
            .unwrap();
        // Still used by the duplicate: kept, but no longer owned by `a`.
        let kept = v
            .get::<Identity>(Collection::Identities, iid)
            .unwrap()
            .data
            .unwrap();
        assert_eq!(kept.for_host, None);

        // A host with its own identity and no duplicates takes it along.
        let c = save_host_with_credentials(
            &v,
            None,
            Base::Latest,
            host("c"),
            inline_pw("u", Some("p")),
        )
        .unwrap();
        let ciid = c.host.data.as_ref().unwrap().identity_id.unwrap();
        release_for_deleted_host(&v, c.host.data.as_ref().unwrap(), c.host.id).unwrap();
        assert!(matches!(
            v.get::<Identity>(Collection::Identities, ciid),
            Err(VaultError::Deleted { .. })
        ));
        let _ = b;
    }

    // -- the password for sudo ---------------------------------------------------------------------

    fn sudo_pw(pw: &str) -> SudoCredentials {
        SudoCredentials::Password {
            password: Some(pw.into()),
        }
    }

    /// What the form sends when the password field is left empty.
    fn sudo_unchanged() -> SudoCredentials {
        SudoCredentials::Password { password: None }
    }

    /// Create `host` (`id` = `None`) or save over it.
    fn save(
        v: &Vault,
        id: Option<Uuid>,
        label: &str,
        creds: HostCredentials,
        sudo: SudoCredentials,
    ) -> Result<Record<Host>, HostCredError> {
        save_host_with_sudo(v, id, Base::Latest, host(label), creds, sudo).map(|o| o.host)
    }

    fn data(h: &Record<Host>) -> &Host {
        h.data.as_ref().unwrap()
    }

    fn sudo_id(h: &Record<Host>) -> Uuid {
        data(h).sudo.as_ref().unwrap().identity_id.unwrap()
    }

    fn identity(v: &Vault, id: Uuid) -> Identity {
        v.get::<Identity>(Collection::Identities, id)
            .unwrap()
            .data
            .unwrap()
    }

    fn password(i: &Identity) -> &str {
        match &i.auth {
            AuthMethod::Password { password } => password,
            other => panic!("not a password: {other:?}"),
        }
    }

    fn count(v: &Vault) -> usize {
        v.list::<Identity>(Collection::Identities)
            .unwrap()
            .records
            .iter()
            .filter(|r| r.data.is_some())
            .count()
    }

    fn deleted(v: &Vault, id: Uuid) -> bool {
        matches!(
            v.get::<Identity>(Collection::Identities, id),
            Err(VaultError::Deleted { .. })
        )
    }

    fn keychain(v: &Vault, user: &str, auth: AuthMethod) -> Uuid {
        v.insert(
            Collection::Identities,
            &Identity {
                label: "keychain".into(),
                username: user.into(),
                auth,
                notes: String::new(),
                for_host: None,
                totp: None,
            },
        )
        .unwrap()
        .id
    }

    fn pw(p: &str) -> AuthMethod {
        AuthMethod::Password { password: p.into() }
    }

    fn agent_login(user: &str) -> HostCredentials {
        HostCredentials::Inline {
            username: user.into(),
            auth: InlineAuth::Agent,
            save_to_keychain: None,
        }
    }

    #[test]
    fn old_hosts_gain_no_new_json_and_an_unknown_mode_is_off_and_left_alone() {
        let (_d, v) = vault();
        let old: Host =
            serde_json::from_str(r#"{"label":"old","hostname":"h","port":22}"#).unwrap();
        assert!(old.sudo.is_none());
        let saved = save_host_with_credentials(&v, None, Base::Latest, old, HostCredentials::Ask)
            .unwrap()
            .host;
        assert!(!serde_json::to_string(data(&saved))
            .unwrap()
            .contains("sudo"));

        let newer: Host = serde_json::from_str(
            r#"{"label":"new","hostname":"h","port":22,"sudo":{"mode":"auto"}}"#,
        )
        .unwrap();
        assert!(!newer.sudo.as_ref().unwrap().asks());
        let id = v.insert(Collection::Hosts, &newer).unwrap().id;
        // `Keep` goes by the vault, whatever the form sent along.
        let mut sent = host("new");
        sent.sudo = Some(SudoFill {
            mode: "ask".into(),
            identity_id: None,
        });
        let kept = save_host_with_sudo(
            &v,
            Some(id),
            Base::Latest,
            sent.clone(),
            HostCredentials::Ask,
            SudoCredentials::Keep,
        )
        .unwrap();
        assert_eq!(data(&kept.host).sudo, newer.sudo);
        // And a new host has nothing to keep.
        let fresh = save_host_with_sudo(
            &v,
            None,
            Base::Latest,
            sent,
            HostCredentials::Ask,
            SudoCredentials::Keep,
        )
        .unwrap();
        assert_eq!(data(&fresh.host).sudo, None);
    }

    #[test]
    fn a_separate_sudo_password_is_its_own_identity_under_the_login_name() {
        let (_d, v) = vault();
        let a = save(&v, None, "web", agent_login("ali"), sudo_pw("sudo-1")).unwrap();
        let sid = sudo_id(&a);
        assert!(data(&a).sudo.as_ref().unwrap().asks());
        assert_ne!(Some(sid), data(&a).identity_id);
        let own = identity(&v, sid);
        assert_eq!(
            (own.username.as_str(), own.for_host, password(&own)),
            ("ali", Some(a.id), "sudo-1")
        );

        // Left empty it stays; typed again it is replaced in the same record.
        let b = save(
            &v,
            Some(a.id),
            "web",
            HostCredentials::Keep,
            sudo_unchanged(),
        )
        .unwrap();
        assert_eq!(password(&identity(&v, sudo_id(&b))), "sudo-1");
        let c = save(
            &v,
            Some(a.id),
            "web",
            HostCredentials::Keep,
            sudo_pw("sudo-2"),
        )
        .unwrap();
        assert_eq!(sudo_id(&c), sid);
        assert_eq!(password(&identity(&v, sid)), "sudo-2");
        assert_eq!(count(&v), 2);
    }

    #[test]
    fn a_new_login_name_never_takes_over_the_old_ones_sudo_password() {
        let (_d, v) = vault();
        let a = save(&v, None, "web", agent_login("ali"), sudo_pw("sudo-1")).unwrap();
        let sid = sudo_id(&a);
        // The form's empty field asks for the new account's password, and saves nothing.
        let err = save(&v, Some(a.id), "web", agent_login("bob"), sudo_unchanged()).unwrap_err();
        assert!(err.to_string().contains("is for ali"), "{err}");
        assert_eq!(data(&v.get::<Host>(Collection::Hosts, a.id).unwrap()).label, "web");
        // Kept as it is (also by callers that know nothing of sudo) it stays ali's, which a session as bob refuses.
        for user in ["bob", "ali"] {
            let kept = save_host_with_credentials(&v, Some(a.id), Base::Latest, host("web"), agent_login(user)).unwrap();
            assert_eq!(sudo_id(&kept.host), sid);
            assert_eq!(identity(&v, sid).username, "ali");
        }
        let b = save(&v, Some(a.id), "web", agent_login("bob"), sudo_pw("sudo-2")).unwrap();
        let own = identity(&v, sudo_id(&b));
        assert_eq!((sudo_id(&b), own.username.as_str(), password(&own)), (sid, "bob", "sudo-2"));
    }

    #[test]
    fn the_login_name_may_come_from_a_group_default() {
        let (_d, v) = vault();
        let login = keychain(&v, "deploy", AuthMethod::Agent);
        v.insert(
            Collection::Groups,
            &crate::models::HostGroup {
                path: "Prod".into(),
                default_identity_id: Some(login),
                ..Default::default()
            },
        )
        .unwrap();
        let mut h = host("web");
        h.group = "Prod".into();
        let out = save_host_with_sudo(
            &v,
            None,
            Base::Latest,
            h,
            HostCredentials::Ask,
            sudo_pw("sudo-1"),
        )
        .unwrap();
        assert_eq!(identity(&v, sudo_id(&out.host)).username, "deploy");
    }

    #[test]
    fn a_refused_sudo_password_writes_nothing() {
        let (_d, v) = vault();
        for (creds, sudo, why) in [
            (
                agent_login("ali"),
                sudo_unchanged(),
                "Enter the sudo password",
            ),
            (agent_login("ali"), sudo_pw(""), "Enter the sudo password"),
            (agent_login("ali"), sudo_pw("a\nb"), "control characters"),
            (
                agent_login("ali"),
                sudo_pw("a\u{1b}b"),
                "control characters",
            ),
            (HostCredentials::Ask, sudo_pw("sudo-1"), "saved username"),
        ] {
            let err = save(&v, None, "web", creds, sudo).unwrap_err().to_string();
            assert!(err.contains(why) && !err.contains("sudo-1"), "{err}");
        }
        assert_eq!(count(&v), 0);
        assert!(v
            .list::<Host>(Collection::Hosts)
            .unwrap()
            .records
            .is_empty());

        // Dropping the login keeps the password, for whoever logs in as ali by hand.
        let a = save(&v, None, "web", agent_login("ali"), sudo_pw("sudo-1")).unwrap();
        let b = save(&v, Some(a.id), "web", HostCredentials::Ask, SudoCredentials::Keep).unwrap();
        assert_eq!((data(&b).identity_id, sudo_id(&b)), (None, sudo_id(&a)));
        assert_eq!(identity(&v, sudo_id(&a)).username, "ali");
        save(&v, Some(a.id), "web", HostCredentials::Keep, SudoCredentials::Off).unwrap();
        assert_eq!(count(&v), 0);
    }

    #[test]
    fn a_keychain_credential_for_sudo_must_exist_and_be_a_password() {
        let (_d, v) = vault();
        let agent = keychain(&v, "ali", AuthMethod::Agent);
        for (identity_id, why) in [(Uuid::new_v4(), "no longer exists"), (agent, "password")] {
            let sudo = SudoCredentials::Identity { identity_id };
            let err = save(&v, None, "web", agent_login("ali"), sudo).unwrap_err();
            assert!(err.to_string().contains(why), "{err}");
        }
        assert_eq!(count(&v), 1);
    }

    #[test]
    fn switching_between_every_pair_of_sudo_modes_leaves_nothing_behind() {
        let (_d, v) = vault();
        let shared = keychain(&v, "ali", pw("kc"));
        let mode = |n: usize| match n {
            0 => SudoCredentials::Off,
            1 => SudoCredentials::Login,
            2 => SudoCredentials::Identity {
                identity_id: shared,
            },
            3 => sudo_pw("sudo-1"),
            _ => SudoCredentials::Keep,
        };
        for from in 0..4 {
            for to in 0..5 {
                let a = save(&v, None, "web", inline_pw("ali", Some("login")), mode(from)).unwrap();
                let b = save(&v, Some(a.id), "web", HostCredentials::Keep, mode(to)).unwrap();
                let used = data(&b).sudo.as_ref().and_then(|s| s.identity_id);
                let mut owned: Vec<Uuid> = v
                    .list::<Identity>(Collection::Identities)
                    .unwrap()
                    .records
                    .into_iter()
                    .filter(|r| r.data.as_ref().and_then(|d| d.for_host) == Some(a.id))
                    .map(|r| r.id)
                    .collect();
                owned.sort();
                let mut expected: Vec<Uuid> = [data(&b).identity_id, used]
                    .into_iter()
                    .flatten()
                    .filter(|i| *i != shared)
                    .collect();
                expected.sort();
                assert_eq!(owned, expected, "from {from} to {to}");
                assert!(!deleted(&v, shared));
                release_for_deleted_host(&v, data(&b), b.id).unwrap();
                v.delete(Collection::Hosts, b.id, Base::Latest).unwrap();
                assert_eq!(count(&v), 1, "from {from} to {to}");
            }
        }
    }

    #[test]
    fn a_host_conflict_leaves_both_passwords_as_they_were() {
        let (_d, v) = vault();
        let a = save(
            &v,
            None,
            "web",
            inline_pw("ali", Some("login")),
            sudo_pw("sudo-1"),
        )
        .unwrap();
        let sid = sudo_id(&a);
        save(
            &v,
            Some(a.id),
            "renamed here",
            HostCredentials::Keep,
            SudoCredentials::Keep,
        )
        .unwrap();
        for sudo in [SudoCredentials::Off, sudo_pw("sudo-2")] {
            let err = save_host_with_sudo(
                &v,
                Some(a.id),
                Base::Rev(a.rev),
                host("renamed there"),
                inline_pw("bob", Some("other")),
                sudo,
            )
            .unwrap_err();
            assert!(
                matches!(err, HostCredError::Vault(VaultError::Conflict(_))),
                "{err}"
            );
        }
        let own = identity(&v, sid);
        assert_eq!((own.username.as_str(), password(&own)), ("ali", "sudo-1"));
        assert_eq!(
            password(&identity(&v, data(&a).identity_id.unwrap())),
            "login"
        );
        assert_eq!(count(&v), 2);
    }

    /// A host with its own sudo password and a duplicate of it, as the frontend makes one.
    fn original_and_copy(v: &Vault) -> (Record<Host>, Record<Host>) {
        let a = save(v, None, "web", agent_login("ali"), sudo_pw("sudo-1")).unwrap();
        let mut dup = data(&a).clone();
        dup.label = "web (copy)".into();
        let b = v.insert(Collection::Hosts, &dup).unwrap();
        (a, b)
    }

    #[test]
    fn a_new_password_on_a_duplicate_leaves_the_original_alone() {
        let (_d, v) = vault();
        let (a, b) = original_and_copy(&v);
        let b = save(
            &v,
            Some(b.id),
            "web (copy)",
            HostCredentials::Keep,
            sudo_pw("sudo-2"),
        )
        .unwrap();
        assert_ne!(sudo_id(&b), sudo_id(&a));
        assert_eq!(identity(&v, sudo_id(&b)).for_host, Some(b.id));
        assert_eq!(password(&identity(&v, sudo_id(&b))), "sudo-2");
        let original = identity(&v, sudo_id(&a));
        assert_eq!(
            (password(&original), original.for_host),
            ("sudo-1", Some(a.id))
        );
    }

    #[test]
    fn an_empty_password_on_a_duplicate_keeps_the_shared_one() {
        let (_d, v) = vault();
        let (a, b) = original_and_copy(&v);
        for sudo in [sudo_unchanged(), SudoCredentials::Keep] {
            let b = save(&v, Some(b.id), "web (copy)", HostCredentials::Keep, sudo).unwrap();
            assert_eq!(sudo_id(&b), sudo_id(&a));
            assert!(data(&b).sudo.as_ref().unwrap().asks());
        }
        assert_eq!(password(&identity(&v, sudo_id(&a))), "sudo-1");

    }

    #[test]
    fn a_new_password_on_the_original_never_reaches_a_duplicate() {
        let (_d, v) = vault();
        let (a, b) = original_and_copy(&v);
        let a2 = save(&v, Some(a.id), "web", HostCredentials::Keep, sudo_pw("sudo-2")).unwrap();
        assert_ne!(sudo_id(&a2), sudo_id(&b));
        assert_eq!(password(&identity(&v, sudo_id(&a2))), "sudo-2");
        // The copy keeps what it had, now an ordinary Keychain credential.
        let left = identity(&v, sudo_id(&b));
        assert_eq!((password(&left), left.for_host), ("sudo-1", None));
    }

    #[test]
    fn either_of_two_duplicates_can_be_deleted_or_turned_off() {
        for first in 0..2 {
            let (_d, v) = vault();
            let (a, b) = original_and_copy(&v);
            let (gone, left) = if first == 0 { (&a, &b) } else { (&b, &a) };
            release_for_deleted_host(&v, data(gone), gone.id).unwrap();
            v.delete(Collection::Hosts, gone.id, Base::Latest).unwrap();
            assert_eq!(password(&identity(&v, sudo_id(left))), "sudo-1");

            let (_d, v) = vault();
            let (a, b) = original_and_copy(&v);
            let (off, left) = if first == 0 { (&a, &b) } else { (&b, &a) };
            save(
                &v,
                Some(off.id),
                "off",
                HostCredentials::Keep,
                SudoCredentials::Off,
            )
            .unwrap();
            assert_eq!(password(&identity(&v, sudo_id(left))), "sudo-1");
        }
    }

    /// The host's own login password, also picked as its sudo credential.
    fn one_record_for_both(v: &Vault) -> Record<Host> {
        let a = save(
            v,
            None,
            "web",
            inline_pw("ali", Some("login")),
            SudoCredentials::Off,
        )
        .unwrap();
        let sudo = SudoCredentials::Identity {
            identity_id: data(&a).identity_id.unwrap(),
        };
        save(v, Some(a.id), "web", HostCredentials::Keep, sudo).unwrap()
    }

    #[test]
    fn a_record_that_is_both_login_and_sudo_is_never_pulled_from_under_either() {
        let (_d, v) = vault();
        let a = one_record_for_both(&v);
        let login = sudo_id(&a);
        // Off: the login stays.
        save(
            &v,
            Some(a.id),
            "web",
            HostCredentials::Keep,
            SudoCredentials::Off,
        )
        .unwrap();
        assert!(!deleted(&v, login));

        // The login moves away: sudo keeps the record, until it is turned off too.
        let a = one_record_for_both(&v);
        let login = sudo_id(&a);
        let other = keychain(&v, "bob", AuthMethod::Agent);
        let moved = HostCredentials::Identity { identity_id: other };
        let b = save(&v, Some(a.id), "web", moved, SudoCredentials::Keep).unwrap();
        assert_eq!(sudo_id(&b), login);
        assert_eq!(identity(&v, login).username, "ali");
        save(
            &v,
            Some(a.id),
            "web",
            HostCredentials::Keep,
            SudoCredentials::Off,
        )
        .unwrap();
        assert!(deleted(&v, login));

        // The login turns into something without a password: sudo keeps the old one.
        let a = one_record_for_both(&v);
        let b = save(
            &v,
            Some(a.id),
            "web",
            agent_login("ali"),
            SudoCredentials::Keep,
        )
        .unwrap();
        assert_ne!(sudo_id(&b), sudo_id(&a));
        assert_eq!(password(&identity(&v, sudo_id(&b))), "login");

        // Typing a sudo password of its own never overwrites the login's.
        let a = one_record_for_both(&v);
        let b = save(
            &v,
            Some(a.id),
            "web",
            HostCredentials::Keep,
            sudo_pw("sudo-1"),
        )
        .unwrap();
        assert_ne!(sudo_id(&b), sudo_id(&a));
        assert_eq!(
            password(&identity(&v, data(&b).identity_id.unwrap())),
            "login"
        );

        // Deleting the host takes a shared record once.
        let a = one_record_for_both(&v);
        release_for_deleted_host(&v, data(&a), a.id).unwrap();
        assert!(deleted(&v, sudo_id(&a)));
    }

    #[test]
    fn deleting_a_credential_turns_sudo_off_rather_than_falling_back_to_the_login() {
        let id = Uuid::new_v4();
        let other = Uuid::new_v4();
        let ask = |identity_id| {
            Some(SudoFill {
                mode: "ask".into(),
                identity_id,
            })
        };

        let mut h = host("sudo only");
        (h.identity_id, h.sudo) = (Some(other), ask(Some(id)));
        let was = detach_identity(&mut h, id).unwrap();
        assert_eq!((h.identity_id, &h.sudo), (Some(other), &None));
        // Undo gives back what it was used for, and nothing it wasn't.
        let mut undone = Host { identity_id: None, ..h.clone() };
        assert!(reattach_identity(&mut undone, id, &was));
        assert_eq!((undone.identity_id, &undone.sudo), (None, &ask(Some(id))));
        // Unless sudo was set up again meanwhile.
        let mut chosen = Host { sudo: ask(None), ..h.clone() };
        assert!(!reattach_identity(&mut chosen, id, &was));
        assert_eq!(chosen.sudo, ask(None));

        (h.identity_id, h.sudo) = (Some(id), ask(Some(id)));
        let was = detach_identity(&mut h, id).unwrap();
        assert_eq!((h.identity_id, &h.sudo), (None, &None));
        assert!(reattach_identity(&mut h, id, &was));
        assert_eq!((h.identity_id, &h.sudo), (Some(id), &ask(Some(id))));

        // A host filling the login password still does, with whatever login it gets next.
        (h.identity_id, h.sudo) = (Some(id), ask(None));
        assert!(detach_identity(&mut h, id).is_some());
        assert_eq!((h.identity_id, &h.sudo), (None, &ask(None)));

        (h.identity_id, h.sudo) = (Some(other), ask(Some(other)));
        assert!(detach_identity(&mut h, id).is_none());
        assert_eq!(h.sudo, ask(Some(other)));
    }
}
