//! Showing and copying stored secrets (passwords, private keys, passphrases)
//! requires re-entering the master password, like a password manager.
//!
//! * A correct password opens a short grace window, so revealing several
//!   secrets in a row asks once.
//! * Wrong passwords are counted; after [`MAX_FAILURES`] the gate refuses
//!   every attempt for a growing lockout, without even checking the password.
//! * Locking the vault or pressing "hide" closes the window.
//!
//! * Filling a saved sudo password asks once too, with a window of its own
//!   ([`FILL_GRACE`]): neither window opens the other.
//!
//! The gate is time-injectable so its rules can be unit tested.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::AuthMethod;

pub const GRACE: Duration = Duration::from_secs(120);
/// How long sudo passwords can be filled after the master password or the last
/// fill. As long as sudo itself remembers a password.
pub const FILL_GRACE: Duration = Duration::from_secs(15 * 60);
pub const MAX_FAILURES: u32 = 5;
pub const BASE_LOCKOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateError {
    /// No password given and no open grace window: ask the user.
    ReauthRequired,
    WrongPassword {
        attempts_left: u32,
    },
    LockedOut {
        retry_in: Duration,
    },
}

#[derive(Debug, Default)]
pub struct RevealGate {
    open_until: Option<Instant>,
    /// The vault sudo passwords may be filled from, and until when.
    fill_until: Option<(Uuid, Instant)>,
    failures: u32,
    locked_until: Option<Instant>,
    lockouts: u32,
}

impl RevealGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self, now: Instant) -> bool {
        self.open_until.is_some_and(|t| now < t)
    }

    /// Seconds left in the grace window, for the UI.
    pub fn remaining(&self, now: Instant) -> Duration {
        self.open_until
            .map(|t| t.saturating_duration_since(now))
            .unwrap_or_default()
    }

    /// Decide whether a reveal may proceed. `verify` checks the supplied
    /// master password and is only called when one was given and the gate
    /// isn't locked out.
    pub fn check(
        &mut self,
        now: Instant,
        password: Option<&[u8]>,
        verify: impl FnOnce(&[u8]) -> bool,
    ) -> Result<(), GateError> {
        let open = self.is_open(now);
        self.attempt(now, password, open, verify)?;
        if password.is_some() {
            self.open_until = Some(now + GRACE);
        }
        Ok(())
    }

    /// As [`check`](Self::check), for filling a sudo password from `vault`.
    /// Wrong passwords count together with those of a reveal. Passing does
    /// not keep the window open; only a password that was sent does (see
    /// [`filled`](Self::filled)), so a fill the host refuses buys no time.
    pub fn check_fill(
        &mut self,
        now: Instant,
        vault: Uuid,
        password: Option<&[u8]>,
        verify: impl FnOnce(&[u8]) -> bool,
    ) -> Result<(), GateError> {
        let open = self
            .fill_until
            .is_some_and(|(id, until)| id == vault && now < until);
        self.attempt(now, password, open, verify)?;
        if password.is_some() {
            self.fill_until = Some((vault, now + FILL_GRACE));
        }
        Ok(())
    }

    /// A sudo password from `vault` was sent: its window runs from now.
    pub fn filled(&mut self, now: Instant, vault: Uuid) {
        if let Some((id, until)) = &mut self.fill_until {
            if *id == vault && now < *until {
                *until = now + FILL_GRACE;
            }
        }
    }

    fn attempt(
        &mut self,
        now: Instant,
        password: Option<&[u8]>,
        open: bool,
        verify: impl FnOnce(&[u8]) -> bool,
    ) -> Result<(), GateError> {
        if let Some(until) = self.locked_until {
            if now < until {
                return Err(GateError::LockedOut {
                    retry_in: until - now,
                });
            }
            self.locked_until = None;
        }
        match password {
            None if open => Ok(()),
            None => Err(GateError::ReauthRequired),
            Some(pw) => {
                if verify(pw) {
                    self.failures = 0;
                    self.lockouts = 0;
                    Ok(())
                } else {
                    self.failures += 1;
                    self.lock();
                    if self.failures >= MAX_FAILURES {
                        self.failures = 0;
                        self.lockouts += 1;
                        // 30s, 60s, 120s ... capped at 15 minutes.
                        let factor = 1u32 << (self.lockouts - 1).min(5);
                        let wait = (BASE_LOCKOUT * factor).min(Duration::from_secs(900));
                        self.locked_until = Some(now + wait);
                        Err(GateError::LockedOut { retry_in: wait })
                    } else {
                        Err(GateError::WrongPassword {
                            attempts_left: MAX_FAILURES - self.failures,
                        })
                    }
                }
            }
        }
    }

    /// If reveals are locked out, how long until they're allowed again.
    /// Checked before the (slow) password derivation, so a lockout also stops
    /// an attacker from making the app burn CPU on guesses.
    pub fn locked_out(&self, now: Instant) -> Option<Duration> {
        self.locked_until.filter(|t| now < *t).map(|t| t - now)
    }

    /// Close the reveal window (the user pressed "hide").
    pub fn close(&mut self) {
        self.open_until = None;
    }

    /// Close every window: the vault was locked, or a password was wrong.
    pub fn lock(&mut self) {
        self.open_until = None;
        self.fill_until = None;
    }
}

/// The secret parts of an identity, as shown to the user.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Revealed {
    pub password: Option<String>,
    pub private_key: Option<String>,
    pub passphrase: Option<String>,
    /// The one-time-code secret, when the identity has one.
    #[serde(default)]
    pub totp: Option<String>,
}

impl From<&AuthMethod> for Revealed {
    fn from(a: &AuthMethod) -> Self {
        match a {
            AuthMethod::Password { password } => Self {
                password: Some(password.clone()),
                ..Self::default()
            },
            AuthMethod::PrivateKey {
                private_key,
                passphrase,
                ..
            } => Self {
                private_key: Some(private_key.clone()),
                passphrase: passphrase.clone(),
                ..Self::default()
            },
            AuthMethod::KeyFile { passphrase, .. } => Self {
                passphrase: passphrase.clone(),
                ..Self::default()
            },
            // Key Manager keys are revealed from the Key Manager.
            AuthMethod::Key { .. } | AuthMethod::Agent => Self::default(),
        }
    }
}

/// Merge an edited identity's auth with the stored one: secrets left empty in
/// the form keep their stored value when the auth type is unchanged. Returns
/// an error message when a new auth type is missing its secret.
pub fn merge_auth(edited: AuthMethod, stored: Option<&AuthMethod>) -> Result<AuthMethod, String> {
    match (edited, stored) {
        (AuthMethod::Password { password }, Some(AuthMethod::Password { password: old }))
            if password.is_empty() =>
        {
            Ok(AuthMethod::Password {
                password: old.clone(),
            })
        }
        (AuthMethod::Password { password }, _) if password.is_empty() => {
            Err("Enter a password".into())
        }
        (
            AuthMethod::PrivateKey {
                private_key,
                passphrase,
                certificate,
            },
            Some(AuthMethod::PrivateKey {
                private_key: old_key,
                passphrase: old_pass,
                certificate: old_cert,
            }),
        ) if private_key.is_empty() => Ok(AuthMethod::PrivateKey {
            private_key: old_key.clone(),
            passphrase: match passphrase {
                Some(p) if !p.is_empty() => Some(p),
                _ => old_pass.clone(),
            },
            certificate: certificate.or_else(|| old_cert.clone()),
        }),
        (
            AuthMethod::KeyFile { path, passphrase },
            Some(AuthMethod::KeyFile {
                passphrase: old_pass,
                ..
            }),
        ) if passphrase.as_deref().unwrap_or("").is_empty() => Ok(AuthMethod::KeyFile {
            path,
            passphrase: old_pass.clone(),
        }),
        (AuthMethod::KeyFile { path, .. }, _) if path.trim().is_empty() => {
            Err("Choose a key file".into())
        }
        (AuthMethod::PrivateKey { private_key, .. }, _) if private_key.is_empty() => {
            Err("Paste a private key".into())
        }
        (other, _) => Ok(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: &[u8] = b"master";
    fn verify(pw: &[u8]) -> bool {
        pw == RIGHT
    }

    #[test]
    fn grace_window_opens_and_expires() {
        let mut g = RevealGate::new();
        let t0 = Instant::now();
        assert_eq!(g.check(t0, None, verify), Err(GateError::ReauthRequired));
        assert_eq!(g.check(t0, Some(RIGHT), verify), Ok(()));
        // Within the window, no password needed.
        assert_eq!(g.check(t0 + Duration::from_secs(60), None, verify), Ok(()));
        assert!(g.remaining(t0 + Duration::from_secs(60)) <= Duration::from_secs(60));
        // After it, asked again.
        assert_eq!(
            g.check(t0 + GRACE + Duration::from_secs(1), None, verify),
            Err(GateError::ReauthRequired)
        );
        // close() ends it early.
        g.check(t0, Some(RIGHT), verify).unwrap();
        g.close();
        assert_eq!(g.check(t0, None, verify), Err(GateError::ReauthRequired));
    }

    #[test]
    fn filling_has_a_window_of_its_own_for_one_vault() {
        let (vault, other) = (Uuid::new_v4(), Uuid::new_v4());
        let mut g = RevealGate::new();
        let t0 = Instant::now();
        // A reveal does not allow a fill, nor a fill a reveal.
        g.check(t0, Some(RIGHT), verify).unwrap();
        assert_eq!(g.check_fill(t0, vault, None, verify), Err(GateError::ReauthRequired));
        g.close();
        g.check_fill(t0, vault, Some(RIGHT), verify).unwrap();
        assert_eq!(g.check(t0, None, verify), Err(GateError::ReauthRequired));
        // "Hide" is about reveals. Asking again does not keep it open: left alone it ends.
        g.close();
        let t1 = t0 + FILL_GRACE - Duration::from_secs(1);
        assert_eq!(g.check_fill(t1, other, None, verify), Err(GateError::ReauthRequired));
        assert_eq!(g.check_fill(t1, vault, None, verify), Ok(()));
        assert_eq!(g.check_fill(t0 + FILL_GRACE, vault, None, verify), Err(GateError::ReauthRequired));
        // A password that was sent does, for this vault only, and not once it has ended.
        g.filled(t1, other);
        assert_eq!(g.check_fill(t0 + FILL_GRACE, vault, None, verify), Err(GateError::ReauthRequired));
        g.filled(t1, vault);
        let t2 = t1 + FILL_GRACE - Duration::from_secs(1);
        assert_eq!(g.check_fill(t2, vault, None, verify), Ok(()));
        assert_eq!(g.check_fill(t2 + Duration::from_secs(1), vault, None, verify), Err(GateError::ReauthRequired));
        g.filled(t2 + Duration::from_secs(1), vault);
        assert_eq!(g.check_fill(t2 + Duration::from_secs(1), vault, None, verify), Err(GateError::ReauthRequired));
        // Locking ends it, and so does a wrong password, which counts for both.
        g.check_fill(t2, vault, Some(RIGHT), verify).unwrap();
        g.lock();
        assert_eq!(g.check_fill(t2, vault, None, verify), Err(GateError::ReauthRequired));
        g.check_fill(t2, vault, Some(RIGHT), verify).unwrap();
        for _ in 0..MAX_FAILURES {
            assert!(g.check(t2, Some(b"nope"), verify).is_err());
        }
        assert!(matches!(g.check_fill(t2, vault, None, verify), Err(GateError::LockedOut { .. })));
        assert!(matches!(g.check_fill(t2, vault, Some(RIGHT), verify), Err(GateError::LockedOut { .. })));
    }

    #[test]
    fn wrong_passwords_lock_out_with_backoff() {
        let mut g = RevealGate::new();
        let t0 = Instant::now();
        for left in (1..MAX_FAILURES).rev() {
            assert_eq!(
                g.check(t0, Some(b"nope"), verify),
                Err(GateError::WrongPassword {
                    attempts_left: left
                })
            );
        }
        assert_eq!(
            g.check(t0, Some(b"nope"), verify),
            Err(GateError::LockedOut {
                retry_in: BASE_LOCKOUT
            })
        );
        // Even the right password is refused during the lockout, unchecked.
        let mut called = false;
        let r = g.check(t0 + Duration::from_secs(5), Some(RIGHT), |_| {
            called = true;
            true
        });
        assert!(matches!(r, Err(GateError::LockedOut { .. })));
        assert!(!called);
        // After it expires, the right password works and resets counters.
        let t1 = t0 + BASE_LOCKOUT + Duration::from_secs(1);
        assert_eq!(g.check(t1, Some(RIGHT), verify), Ok(()));
        // A second round of failures locks out for longer.
        let mut g = RevealGate::new();
        for _ in 0..MAX_FAILURES {
            let _ = g.check(t0, Some(b"x"), verify);
        }
        let t2 = t0 + BASE_LOCKOUT + Duration::from_secs(1);
        for _ in 0..MAX_FAILURES - 1 {
            let _ = g.check(t2, Some(b"x"), verify);
        }
        assert_eq!(
            g.check(t2, Some(b"x"), verify),
            Err(GateError::LockedOut {
                retry_in: BASE_LOCKOUT * 2
            })
        );
    }

    #[test]
    fn empty_secrets_keep_stored_ones() {
        let pw = AuthMethod::Password {
            password: "old".into(),
        };
        assert_eq!(
            merge_auth(
                AuthMethod::Password {
                    password: "".into()
                },
                Some(&pw)
            ),
            Ok(pw.clone())
        );
        assert_eq!(
            merge_auth(
                AuthMethod::Password {
                    password: "new".into()
                },
                Some(&pw)
            ),
            Ok(AuthMethod::Password {
                password: "new".into()
            })
        );
        assert!(merge_auth(
            AuthMethod::Password {
                password: "".into()
            },
            None
        )
        .is_err());

        let key = AuthMethod::PrivateKey {
            private_key: "K".into(),
            passphrase: Some("P".into()),
            certificate: None,
        };
        assert_eq!(
            merge_auth(
                AuthMethod::PrivateKey {
                    private_key: "".into(),
                    passphrase: None,
                    certificate: None
                },
                Some(&key)
            ),
            Ok(key.clone())
        );
        assert_eq!(
            merge_auth(
                AuthMethod::PrivateKey {
                    private_key: "".into(),
                    passphrase: Some("P2".into()),
                    certificate: None
                },
                Some(&key)
            ),
            Ok(AuthMethod::PrivateKey {
                private_key: "K".into(),
                passphrase: Some("P2".into()),
                certificate: None
            })
        );
        // Switching type needs the new secret.
        assert!(merge_auth(
            AuthMethod::PrivateKey {
                private_key: "".into(),
                passphrase: None,
                certificate: None
            },
            Some(&pw)
        )
        .is_err());
        assert_eq!(
            merge_auth(AuthMethod::Agent, Some(&pw)),
            Ok(AuthMethod::Agent)
        );
    }

    #[test]
    fn revealed_parts() {
        let r = Revealed::from(&AuthMethod::PrivateKey {
            private_key: "K".into(),
            passphrase: None,
            certificate: None,
        });
        assert_eq!(r.private_key.as_deref(), Some("K"));
        assert_eq!(r.password, None);
        assert_eq!(Revealed::from(&AuthMethod::Agent), Revealed::default());
    }
}
