//! Offering a saved password when sudo asks for one in a terminal.
//!
//! A [`Watch`] sees one session's output and input, and says when the last line on screen is a sudo password prompt.
//! That is only ever an *offer*: what a server prints can make one appear, and nothing here can send a password. The
//! person accepts an offer, and the session loop (`ssh::run_session`) takes it at most once, right before writing.
//!
//! This module knows nothing of the vault, windows or SSH, so it is all tested directly.
//!
//! The classic prompt strings are from sudo's `plugins/sudoers/po/*.po` at
//! [3d19f16](https://github.com/sudo-project/sudo/tree/3d19f16a6b4e3dbc6c04c1756bd333f45a77b113/plugins/sudoers/po).
//! Their headers mark de, es, fa, ja, ru, zh_CN and zh_TW as public domain (ru also cites sudo's licence).
//! The pt and pt_BR headers cite sudo's [ISC licence](https://github.com/sudo-project/sudo/blob/3d19f16a6b4e3dbc6c04c1756bd333f45a77b113/LICENSE.md).
//! The sudo-rs format follows `src/pam/converse.rs` at
//! [86f3874](https://github.com/trifectatechfoundation/sudo-rs/blob/86f38748ccf4cb3097d5b95fc0c54b0f9948126f/src/pam/converse.rs),
//! licensed Apache-2.0 OR MIT. Only the prompt format is used. Its password labels are Linux-PAM's, from `po/*.po` at
//! [5179235](https://github.com/linux-pam/linux-pam/tree/5179235cc97652c68022931125382cad82d4e41e/po).

mod prompt;
mod reports;
mod tail;
pub mod waiting;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use serde::Serialize;
use tokio::time::Instant;
use zeroize::Zeroizing;

use prompt::Prompt;
use reports::Reports;
use tail::Tail;

const OFFER_TTL: Duration = Duration::from_secs(5 * 60);

/// How long an offer must have stood before it can be taken. The server decides when one appears, so a click or key
/// press that was already on its way must not count. The window waits as long; this holds whatever the window does.
const SETTLE: Duration = Duration::from_millis(500);

/// sudo asks again within a few lines of a wrong password. A later prompt is another command's.
const REPEAT_LINES: usize = 3;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// A sudo prompt that is on screen now and may be answered once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Offer {
    /// Never used twice while the app runs, so an old offer cannot answer another pane's or a later session's.
    pub id: u64,
    /// The account the prompt names. sudo-rs names none.
    pub user: Option<String>,
    /// The account this session logged in as, whose password would be sent.
    pub login: String,
    /// sudo asked again right after a password was filled, so the saved one is probably wrong.
    pub repeat: bool,
}

/// Told of a new offer, and of `None` when the last one no longer stands. Must not block: it runs in the session loop.
pub type Notify = Arc<dyn Fn(Option<Offer>) + Send + Sync>;

/// Watches one session for sudo prompts.
pub struct Watch {
    inner: Arc<Inner>,
}

struct Inner {
    login: String,
    notify: Notify,
    settle: Duration,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    tail: Tail,
    reports: Reports,
    offer: Option<(Offer, Instant)>,
    /// Lines of output since a password was filled, while nothing has been typed.
    lines_since_fill: Option<usize>,
    line_used: bool,
    ended: bool,
    expiry_task: bool,
    published: Option<u64>,
    publishing: bool,
}

impl State {
    fn offer(&self) -> Option<&Offer> {
        self.offer.as_ref().map(|(offer, _)| offer)
    }

    fn ready(&self, id: u64, now: Instant, settle: Duration) -> bool {
        self.offer.as_ref().is_some_and(|(offer, expiry)| offer.id == id && now + OFFER_TTL >= *expiry + settle)
    }

    fn use_line(&mut self) {
        self.offer = None;
        self.line_used = true;
    }
}

impl Inner {
    fn update<T>(&self, update: impl FnOnce(&mut State, Instant) -> T) -> T {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        if state.offer.as_ref().is_some_and(|(_, expiry)| now >= *expiry) {
            state.use_line();
        }
        let result = update(&mut state, now);
        if !state.publishing && state.published != state.offer().map(|offer| offer.id) {
            state.publishing = true;
            drop(state);
            self.publish();
        }
        result
    }

    fn publish(&self) {
        // A callback can read back the watch. Serialize deliveries, dropping the lock for each callback, so an
        // expiration or dismissal on another thread cannot deliver an older value after a newer one.
        loop {
            let offer = {
                let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
                let id = state.offer().map(|offer| offer.id);
                if state.published == id {
                    state.publishing = false;
                    return;
                }
                state.published = id;
                state.offer().cloned()
            };
            (self.notify)(offer);
        }
    }

    async fn expire(weak: Weak<Self>) {
        loop {
            let Some(inner) = weak.upgrade() else { return };
            let deadline = inner.update(|state, _| {
                let expires = state.offer.as_ref().map(|(_, expiry)| *expiry);
                state.expiry_task = expires.is_some();
                expires
            });
            drop(inner);
            let Some(deadline) = deadline else { return };
            tokio::time::sleep_until(deadline).await;
        }
    }
}

impl Watch {
    /// `login` is the account the session logged in as; a prompt that names another is not offered.
    pub fn new(login: String, notify: Notify) -> Self {
        Self::with_settle(login, notify, SETTLE)
    }

    fn with_settle(login: String, notify: Notify, settle: Duration) -> Self {
        Self { inner: Arc::new(Inner { login, notify, settle, state: Mutex::default() }) }
    }

    /// A watch whose offers can be taken at once, for tests about something else.
    #[cfg(test)]
    pub(crate) fn eager(login: String, notify: Notify) -> Self {
        Self::with_settle(login, notify, Duration::ZERO)
    }

    /// Output from the shell, in order, in whatever pieces it arrives.
    pub fn output(&self, bytes: &[u8]) {
        let start_expiry_task = self.inner.update(|state, now| {
            if state.ended {
                return false;
            }
            let lines = state.tail.feed(bytes);
            state.lines_since_fill = state.lines_since_fill.map(|n| n.saturating_add(lines));
            if lines > 0 {
                state.line_used = false;
                state.offer = None;
            }
            if state.line_used {
                return false;
            }
            let prompt = state.tail.prompt(&self.inner.login);
            let Some(prompt) = prompt else {
                state.offer = None;
                return false;
            };
            if state.offer.is_some() {
                return false;
            }
            let offer = Offer {
                id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
                user: matches!(prompt, Prompt::Classic).then(|| self.inner.login.clone()),
                login: self.inner.login.clone(),
                repeat: state.lines_since_fill.is_some_and(|n| n <= REPEAT_LINES),
            };
            state.offer = Some((offer, now + OFFER_TTL));
            // The session loop runs in Tokio. The deadline is also checked on every operation.
            if !state.expiry_task && tokio::runtime::Handle::try_current().is_ok() {
                state.expiry_task = true;
                return true;
            }
            false
        });
        if start_expiry_task {
            // spawn-ok: only started when a runtime is current, checked above
            tokio::spawn(Inner::expire(Arc::downgrade(&self.inner)));
        }
    }

    /// Bytes on their way to the shell. Typing ends an offer; what the terminal reports by itself (focus, mouse,
    /// answers to queries) does not.
    pub fn input(&self, bytes: &[u8]) {
        self.inner.update(|state, _| {
            if state.reports.input(bytes) {
                state.lines_since_fill = None;
                if state.tail.has_text() {
                    state.use_line();
                }
            }
        });
    }

    /// The offer that stands now.
    pub fn current(&self) -> Option<Offer> {
        self.inner.update(|state, _| state.offer().cloned())
    }

    /// Whether offer `id` stands and has stood long enough to be taken.
    pub fn ready(&self, id: u64) -> bool {
        self.inner.update(|state, now| state.ready(id, now, self.inner.settle))
    }

    /// Use up offer `id`. True for exactly one caller, and only while the offer is [`ready`](Self::ready).
    pub fn take(&self, id: u64) -> bool {
        self.inner.update(|state, now| {
            // A report prefix is also a possible keystroke (for example a bare Escape).
            if state.reports.pending() || !state.ready(id, now, self.inner.settle) {
                return false;
            }
            state.use_line();
            state.lines_since_fill = Some(0);
            true
        })
    }

    /// The person said no.
    pub fn dismiss(&self, id: u64) {
        self.inner.update(|state, _| {
            if state.offer().is_some_and(|offer| offer.id == id) {
                state.use_line();
            }
        });
    }

    /// The session is over, or sudo passwords were switched off: nothing can be answered any more, whatever is printed.
    pub fn end(&self) {
        self.inner.update(|state, _| {
            state.use_line();
            state.ended = true;
        });
    }
}

/// A password on its way to a session. Never shown by `Debug`, and cleared when dropped.
pub struct Secret(Zeroizing<Vec<u8>>);

impl Secret {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(Zeroizing::new(bytes))
    }

    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[hidden]")
    }
}

#[cfg(test)]
mod tests;
