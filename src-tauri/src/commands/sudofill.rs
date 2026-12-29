//! Answering a sudo prompt with a saved password: the offer a pane has now, accepting it, and dismissing it. The
//! password is read from the vault here and handed to the session; it never goes to the window.

use super::*;
use crate::ssh::SudoHost;
use crate::sudofill::waiting::Waiting;
use crate::sudofill::{Offer, Secret, Watch};
use crate::vault::Vault;
use zeroize::Zeroize;

pub const EVENT_OFFER: &str = "sudo:offer";

/// Sent to the window that owns the pane. `window` lets the frontend filter the event as well.
#[derive(Debug, Clone, Serialize)]
pub struct OfferEvent {
    pub pane_id: String,
    pub window: String,
    /// `None`: the last offer no longer stands.
    pub offer: Option<Offer>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SudoFillStatus {
    /// Offer saved sudo passwords on this computer, for the hosts set up for it.
    pub enabled: bool,
}

/// The switch as connections and fills read it: any trouble reading the settings counts as off.
pub(super) fn enabled(state: &AppState) -> bool {
    AppConfig::load(&state.config_dir).map(|c| c.sudo_fill_enabled).unwrap_or(false)
}

#[tauri::command]
pub fn sudo_fill_status(state: State<'_, AppState>) -> SudoFillStatus {
    SudoFillStatus { enabled: enabled(&state) }
}

/// Turn sudo passwords on or off for this computer. Off takes effect at once, in open terminals too; on, from the next
/// connection. What is saved for each host stays in the vault either way.
#[tauri::command]
pub fn sudo_fill_set_enabled(state: State<'_, AppState>, enabled: bool) -> ApiResult<SudoFillStatus> {
    let mut cfg = AppConfig::load(&state.config_dir)?;
    cfg.sudo_fill_enabled = enabled;
    cfg.save(&state.config_dir)?;
    if !enabled {
        state.ssh.end_sudo();
    }
    Ok(sudo_fill_status(state))
}

pub(super) fn watch(app: AppHandle, pane_id: String, login: String) -> Arc<Watch> {
    let (notify, mut changes) = tokio::sync::mpsc::channel(1);
    let watch = Arc::new(Watch::new(login, Arc::new(move |_| { let _ = notify.try_send(()); })));
    let last_window = Arc::new(std::sync::Mutex::new(None::<String>));
    // Queue notifications off the session loop, then check both the offer and the pane's owner on delivery.
    tauri::async_runtime::spawn(async move {
        while changes.recv().await.is_some() {
            let (app_handle, pane_id, last_window) = (app.clone(), pane_id.clone(), last_window.clone());
            let _ = app.run_on_main_thread(move || {
                let Some(state) = app_handle.try_state::<AppState>() else { return };
                let offer = state.ssh.sudo_session(&pane_id).and_then(|s| s.watch.current());
                let owner = state.terminals.registry.owner(&pane_id);
                let mut last_window = last_window.lock().unwrap_or_else(|p| p.into_inner());
                let window = match (owner, &offer) {
                    (Some(owner), Some(_)) => {
                        *last_window = Some(owner.clone());
                        Some(owner)
                    }
                    // Disconnect can forget the pane before this clear reaches the window that saw the offer.
                    (owner, None) => owner.or(last_window.take()),
                    (None, Some(_)) => None,
                };
                drop(last_window);
                if let Some(window) = window {
                    let _ = app_handle.emit_to(window.clone(), EVENT_OFFER, OfferEvent { pane_id, window, offer });
                }
            });
        }
    });
    watch
}

fn owns_pane(state: &AppState, window: &tauri::Window, pane_id: &str) -> ApiResult<bool> {
    owns(state, window, pane_id)?;
    // The usual input check also allows unregistered panes. These commands require a saved SSH terminal.
    Ok(state.terminals.registry.owner(pane_id).as_deref() == Some(window.label()))
}

/// The offer a pane has now, for a window that has just taken the terminal over.
#[tauri::command]
pub fn sudo_offer(window: tauri::Window, state: State<'_, AppState>, pane_id: String) -> ApiResult<Option<Offer>> {
    if !owns_pane(&state, &window, &pane_id)? {
        return Ok(None);
    }
    Ok(state.ssh.sudo_session(&pane_id).and_then(|s| s.watch.current()))
}

/// Send the saved password to the pane, once, if offer `offer_id` still stands.
///
/// Whoever is at the keyboard could print a prompt and read what is filled, so this asks for the master password like
/// a reveal does, with a longer window (see `reveal.rs`). Then the host has to confirm that sudo is what is waiting.
#[tauri::command]
pub async fn sudo_fill(
    window: tauri::Window,
    state: State<'_, AppState>,
    pane_id: String,
    offer_id: u64,
    master_password: Option<String>,
) -> ApiResult<()> {
    let master_password = master_password.map(Zeroizing::new);
    if !enabled(&state) {
        return Err(ApiError::new("sudo_off", "Sudo passwords are turned off in Settings."));
    }
    if !owns_pane(&state, &window, &pane_id)? {
        return Err(offer_gone());
    }
    let session = state.ssh.sudo_session(&pane_id).ok_or_else(offer_gone)?;
    if !session.watch.ready(offer_id) {
        return Err(offer_gone());
    }
    let right = check_master_password(&state, master_password.as_ref()).await?;
    let vault_id = state.session.with_vault(|v| Ok(v.vault_id()))?;
    state
        .reveal
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .check_fill(std::time::Instant::now(), vault_id, master_password.as_ref().map(|p| p.as_bytes()), |_| right)
        .map_err(|e| gate_error(e, "Enter your master password to fill the sudo password"))?;
    // Last, so that as little as possible can change between the answer and the password.
    confirmed(session.waiting().await)?;
    let sent = session.fill(offer_id, |host| {
        state.session.with_vault(|vault| {
            Ok(password_for(vault, host).and_then(|secret| {
                // The pane can change hands while the queue is full or the vault is being read.
                if owns_pane(&state, &window, &pane_id)? { Ok(secret) } else { Err(offer_gone()) }
            }))
        })?
    });
    if !sent.await? {
        return Err(offer_gone());
    }
    state.reveal.lock().unwrap_or_else(|p| p.into_inner()).filled(std::time::Instant::now(), vault_id);
    Ok(())
}

#[tauri::command]
pub fn sudo_dismiss(window: tauri::Window, state: State<'_, AppState>, pane_id: String, offer_id: u64) -> ApiResult<()> {
    if !owns_pane(&state, &window, &pane_id)? {
        return Ok(());
    }
    if let Some(session) = state.ssh.sudo_session(&pane_id) {
        session.watch.dismiss(offer_id);
    }
    Ok(())
}

fn offer_gone() -> ApiError {
    ApiError::new("sudo_offer_gone", "sudo is no longer asking for a password here.")
}

/// Only a clear yes will do.
fn confirmed(answer: Waiting) -> ApiResult<()> {
    let why = match answer {
        Waiting::Yes => return Ok(()),
        Waiting::Visible => "This terminal would show the password as it is typed, so it was not sent.",
        Waiting::No => "sudo is not asking for a password on this host, so nothing was sent. The prompt may come from another machine, another account or another program, or from inside a sudo that is already running.",
        Waiting::Unknown => "This host could not confirm that sudo is asking, so the password was not sent. Type it yourself.",
    };
    Err(ApiError::new("sudo_not_waiting", why))
}

fn host_changed() -> ApiError {
    ApiError::new("sudo_host_changed", "This terminal no longer matches the saved host and login. Reconnect to use a saved sudo password.")
}

fn no_password() -> ApiError {
    ApiError::new("sudo_no_password", "There is no saved sudo password for this host.")
}

pub(super) fn login_identity(vault: &Vault, host: &Host) -> Result<Option<Uuid>, crate::keymanager::KeyManagerError> {
    if host.identity_id.is_some() {
        return Ok(host.identity_id);
    }
    let groups = crate::keymanager::load_groups(vault)?;
    Ok(crate::keymanager::effective(host, &groups).identity_id)
}

/// Re-check the saved host and credential against the live session whenever a person accepts an offer.
fn password_for(vault: &Vault, live: &SudoHost) -> ApiResult<Secret> {
    let host = vault.get::<Host>(Collection::Hosts, live.id).ok().and_then(|r| r.data).ok_or_else(host_changed)?;
    let sudo = host.sudo.as_ref().filter(|s| s.asks()).ok_or_else(|| {
        ApiError::new("sudo_off", "Sudo password filling is off for this host.")
    })?;
    // The same address reached another way can be another machine.
    if crate::keymanager::route_of(vault, live.id).map_err(|_| host_changed())?.places() != live.route {
        return Err(host_changed());
    }
    let login = login_identity(vault, &host).map_err(|_| host_changed())?;
    if login.is_none() && live.had_login_identity {
        return Err(host_changed());
    }
    if let Some(login) = login.filter(|id| sudo.identity_id.is_some_and(|sudo_id| sudo_id != *id)) {
        #[derive(Deserialize)]
        struct Login {
            username: String,
        }
        let saved = vault.get::<Login>(Collection::Identities, login).ok().and_then(|r| r.data).ok_or_else(host_changed)?;
        if saved.username != live.login {
            return Err(host_changed());
        }
    }
    let id = sudo.identity_id.or(login).ok_or_else(no_password)?;
    let mut identity = vault.get::<Identity>(Collection::Identities, id).ok().and_then(|r| r.data).ok_or_else(no_password)?;
    identity.totp.zeroize();
    let mut password = match identity.auth {
        AuthMethod::Password { password } => Zeroizing::new(password),
        AuthMethod::PrivateKey { mut private_key, mut passphrase, .. } => {
            private_key.zeroize();
            passphrase.zeroize();
            return Err(no_password());
        }
        AuthMethod::KeyFile { mut passphrase, .. } => {
            passphrase.zeroize();
            return Err(no_password());
        }
        _ => return Err(no_password()),
    };
    if identity.username != live.login {
        return Err(if login == Some(id) {
            host_changed()
        } else {
            ApiError::new("sudo_user_mismatch", "The saved sudo password belongs to a different username than this terminal's login.")
        });
    }
    if password.is_empty() {
        return Err(no_password());
    }
    if password.chars().any(char::is_control) {
        return Err(ApiError::new("sudo_bad_password", "The saved sudo password contains a control character. Type it yourself."));
    }
    Ok(Secret::new(std::mem::take(&mut *password).into_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{HostGroup, SudoFill};
    use crate::vault::{Base, DeviceInfo};

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::TempDir::new().unwrap();
        let (vault, _) = Vault::create(dir.path().join("v"), b"test vault", crate::vault::testutil::opts(false), DeviceInfo::new("test")).unwrap();
        (dir, vault)
    }

    fn identity(username: &str, auth: AuthMethod) -> Identity {
        Identity { label: "test".into(), username: username.into(), auth, notes: String::new(), for_host: None, totp: None }
    }

    fn password(value: &str) -> AuthMethod {
        AuthMethod::Password { password: value.into() }
    }

    fn host(login: Option<Uuid>, sudo: Option<Uuid>) -> Host {
        Host {
            hostname: "host.test".into(), port: 2222, group: "Fleet/Build".into(), identity_id: login,
            sudo: Some(SudoFill { mode: "ask".into(), identity_id: sudo }), ..Default::default()
        }
    }

    fn live(vault: &Vault, host: &Host, had_login_identity: bool) -> SudoHost {
        let id = vault.insert(Collection::Hosts, host).unwrap().id;
        SudoHost { id, route: crate::keymanager::route_of(vault, id).unwrap().places(), login: "tester".into(), had_login_identity }
    }

    #[test]
    fn only_a_clear_yes_from_the_host_lets_a_password_go() {
        assert!(confirmed(Waiting::Yes).is_ok());
        for answer in [Waiting::Visible, Waiting::No, Waiting::Unknown] {
            assert_eq!(confirmed(answer).unwrap_err().code, "sudo_not_waiting");
        }
    }

    #[test]
    fn the_login_password_uses_the_nearest_group_and_is_read_again() {
        let (_dir, vault) = vault();
        for (path, value) in [("Fleet", "outer test password"), ("Fleet/Build", "inner test password")] {
            let id = vault.insert(Collection::Identities, &identity("tester", password(value))).unwrap().id;
            let group = HostGroup { path: path.into(), default_identity_id: Some(id), ..Default::default() };
            vault.insert(Collection::Groups, &group).unwrap();
        }
        let host = host(None, None);
        let live = live(&vault, &host, true);
        assert_eq!(password_for(&vault, &live).unwrap().expose(), b"inner test password");
        let id = login_identity(&vault, &host).unwrap().unwrap();
        vault.put(Collection::Identities, id, &identity("tester", password("rotated test password")), Base::Rev(1)).unwrap();
        assert_eq!(password_for(&vault, &live).unwrap().expose(), b"rotated test password");
        vault.put(Collection::Identities, id, &identity("other", password("rotated test password")), Base::Rev(2)).unwrap();
        assert_eq!(password_for(&vault, &live).unwrap_err().code, "sudo_host_changed");
    }

    #[test]
    fn a_separate_password_works_for_the_actual_one_time_login() {
        let (_dir, vault) = vault();
        let id = vault.insert(Collection::Identities, &identity("tester", password("separate test password"))).unwrap().id;
        let mut live = live(&vault, &host(None, Some(id)), false);
        assert_eq!(password_for(&vault, &live).unwrap().expose(), b"separate test password");
        live.login = "other".into();
        assert_eq!(password_for(&vault, &live).unwrap_err().code, "sudo_user_mismatch");
        live.login = "tester".into();
        vault.delete(Collection::Identities, id, Base::Rev(1)).unwrap();
        assert_eq!(password_for(&vault, &live).unwrap_err().code, "sudo_no_password");
    }

    #[test]
    fn a_key_passphrase_and_passwords_with_control_characters_are_refused() {
        let (_dir, vault) = vault();
        let key = AuthMethod::KeyFile { path: "test key".into(), passphrase: Some("test passphrase".into()) };
        let id = vault.insert(Collection::Identities, &identity("tester", key)).unwrap().id;
        let live = live(&vault, &host(Some(id), None), true);
        assert_eq!(password_for(&vault, &live).unwrap_err().code, "sudo_no_password");
        for (rev, ch) in (1..).zip(['\r', '\n', '\x1b', '\x7f', '\u{85}']) {
            let invalid = format!("test{ch}password");
            vault.put(Collection::Identities, id, &identity("tester", password(&invalid)), Base::Rev(rev)).unwrap();
            let e = password_for(&vault, &live).unwrap_err();
            assert_eq!(e.code, "sudo_bad_password");
            assert!(!e.message.contains(&invalid));
        }
    }

    #[test]
    fn a_new_way_to_the_same_address_is_another_host() {
        let (_dir, vault) = vault();
        let login = vault.insert(Collection::Identities, &identity("tester", password("test password"))).unwrap().id;
        let bastion = |name: &str| vault.insert(Collection::Hosts, &Host { hostname: name.into(), port: 22, identity_id: Some(login), ..Default::default() }).unwrap().id;
        let (one, two) = (bastion("one.test"), bastion("two.test"));
        let mut host = Host { jump_host_id: Some(one), ..host(Some(login), None) };
        let live = live(&vault, &host, true);
        // The connection and the vault describe an unchanged route alike.
        let policy = crate::ssh::HostKeyPolicy::tofu_file(std::path::PathBuf::new());
        assert_eq!(crate::keymanager::resolve_target(&vault, live.id, None, policy).unwrap().route(), live.route);
        assert_eq!(live.route, ["host.test:2222", "one.test:22"]);
        assert!(password_for(&vault, &live).is_ok());
        host.jump_host_id = Some(two);
        vault.put(Collection::Hosts, live.id, &host, Base::Rev(1)).unwrap();
        assert_eq!(password_for(&vault, &live).unwrap_err().code, "sudo_host_changed");
        host.jump_host_id = None;
        vault.put(Collection::Hosts, live.id, &host, Base::Rev(2)).unwrap();
        assert_eq!(password_for(&vault, &live).unwrap_err().code, "sudo_host_changed");
    }

    #[test]
    fn the_saved_host_must_still_ask_and_match_the_terminal() {
        let (_dir, vault) = vault();
        let login = vault.insert(Collection::Identities, &identity("tester", AuthMethod::Agent)).unwrap().id;
        let id = vault.insert(Collection::Identities, &identity("tester", password("separate test password"))).unwrap().id;
        let mut host = host(Some(login), Some(id));
        let mut live = live(&vault, &host, true);
        assert!(password_for(&vault, &live).is_ok());
        let route = std::mem::take(&mut live.route);
        for other in [vec!["other.test:2222".to_string()], vec!["host.test:22".into()]] {
            live.route = other;
            assert_eq!(password_for(&vault, &live).unwrap_err().code, "sudo_host_changed");
        }
        live.route = route;
        assert!(password_for(&vault, &live).is_ok());
        vault.put(Collection::Identities, login, &identity("other", AuthMethod::Agent), Base::Rev(1)).unwrap();
        assert_eq!(password_for(&vault, &live).unwrap_err().code, "sudo_host_changed");
        host.identity_id = None;
        vault.put(Collection::Hosts, live.id, &host, Base::Rev(1)).unwrap();
        assert_eq!(password_for(&vault, &live).unwrap_err().code, "sudo_host_changed");
        host.sudo.as_mut().unwrap().mode = "auto".into();
        vault.put(Collection::Hosts, live.id, &host, Base::Rev(2)).unwrap();
        assert_eq!(password_for(&vault, &live).unwrap_err().code, "sudo_off");
        vault.delete(Collection::Hosts, live.id, Base::Rev(3)).unwrap();
        assert_eq!(password_for(&vault, &live).unwrap_err().code, "sudo_host_changed");
    }
}
