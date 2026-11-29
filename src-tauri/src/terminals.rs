//! Which window a terminal belongs to, and how it moves to another. The session itself (the SSH connection and its
//! shell) already lives in the `SshManager` and is keyed by the pane's id, so it never depended on a window; what a window
//! owned was the *view*: the channel the shell's output is sent down, and the right to type into it. This module is the
//! backend's record of that, and the rules for handing it over:
//!
//! * a pane has one owner window, and only the owner may write to it or resize it (the window is named by Tauri, not by
//!   the page, so a page cannot claim another's terminal);
//! * a move is `begin` (the owner asks), then `complete` (the new window attaches and receives the output so far), or
//!   `abort`; only one move of a pane can be in progress, and nothing changes owner until `complete`;
//! * output is kept in a bounded ring, so the window that takes over can be given what was on screen, in order, with
//!   none missing and none twice (see `Output`).
//!
//! Nothing here touches SSH, a window or a webview, so it is all tested directly.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// The id of the window that is shown first. Terminals start here and come back here.
pub const MAIN: &str = "main";
/// Detached windows are labelled `term-…`.
pub const DETACHED_PREFIX: &str = "term-";

/// How much output is kept for the window that takes a terminal over.
pub const RING_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MoveError {
    #[error("that terminal is not open")]
    Unknown,
    #[error("that terminal belongs to another window")]
    NotOwner,
    #[error("that terminal is already being moved")]
    Busy,
    #[error("that terminal is not being moved to this window")]
    NotExpected,
    #[error("it is already in that window")]
    SameWindow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Attached,
    Moving { to: String, epoch: u64 },
}

#[derive(Debug, Clone)]
struct Entry {
    owner: String,
    /// What the new window needs to draw it (title, what it connects to). Opaque here.
    info: serde_json::Value,
    state: State,
}

#[derive(Default)]
pub struct Registry {
    panes: Mutex<HashMap<String, Entry>>,
    epoch: Mutex<u64>,
}

impl Registry {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
        self.panes.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A terminal opened in `owner`. Connecting again under the same id (a reconnect) keeps the window it is in.
    pub fn register(&self, pane: &str, owner: &str, info: serde_json::Value) {
        let mut all = self.lock();
        match all.get_mut(pane) {
            Some(e) => e.info = info,
            None => {
                all.insert(pane.to_string(), Entry { owner: owner.to_string(), info, state: State::Attached });
            }
        }
    }

    pub fn forget(&self, pane: &str) -> bool {
        self.lock().remove(pane).is_some()
    }

    pub fn owner(&self, pane: &str) -> Option<String> {
        self.lock().get(pane).map(|e| e.owner.clone())
    }

    pub fn info(&self, pane: &str) -> Option<serde_json::Value> {
        self.lock().get(pane).map(|e| e.info.clone())
    }

    /// May `window` type into or resize this pane? A pane that was never registered (a local shell, a console) is not
    /// this module's to refuse.
    pub fn check(&self, pane: &str, window: &str) -> Result<(), MoveError> {
        match self.lock().get(pane) {
            None => Ok(()),
            Some(e) if e.owner == window => Ok(()),
            Some(_) => Err(MoveError::NotOwner),
        }
    }

    /// The owner asks to move the pane to `to`. Nothing changes hands yet.
    pub fn begin(&self, pane: &str, from: &str, to: &str) -> Result<u64, MoveError> {
        let mut all = self.lock();
        let e = all.get_mut(pane).ok_or(MoveError::Unknown)?;
        if e.owner != from {
            return Err(MoveError::NotOwner);
        }
        if e.owner == to {
            return Err(MoveError::SameWindow);
        }
        if e.state != State::Attached {
            return Err(MoveError::Busy);
        }
        let mut n = self.epoch.lock().unwrap_or_else(|p| p.into_inner());
        *n += 1;
        e.state = State::Moving { to: to.to_string(), epoch: *n };
        Ok(*n)
    }

    /// The window the pane is being moved to has attached: it is now the owner. Returns the window it left.
    pub fn complete(&self, pane: &str, window: &str) -> Result<String, MoveError> {
        let mut all = self.lock();
        let e = all.get_mut(pane).ok_or(MoveError::Unknown)?;
        match &e.state {
            State::Moving { to, .. } if to == window => {
                let from = std::mem::replace(&mut e.owner, window.to_string());
                e.state = State::Attached;
                Ok(from)
            }
            _ => Err(MoveError::NotExpected),
        }
    }

    /// The move did not happen (the window failed, closed, or took too long): the pane stays where it was. `epoch`
    /// makes a late abort of an old attempt harmless to a newer one.
    pub fn abort(&self, pane: &str, epoch: Option<u64>) -> bool {
        let mut all = self.lock();
        match all.get_mut(pane) {
            Some(e) => match &e.state {
                State::Moving { epoch: cur, .. } if epoch.is_none_or(|x| x == *cur) => {
                    e.state = State::Attached;
                    true
                }
                _ => false,
            },
            None => false,
        }
    }

    /// Panes being moved to `window` that have not arrived.
    pub fn arriving(&self, window: &str) -> Vec<(String, u64)> {
        self.lock()
            .iter()
            .filter_map(|(p, e)| match &e.state {
                State::Moving { to, epoch } if to == window => Some((p.clone(), *epoch)),
                _ => None,
            })
            .collect()
    }

    /// Panes that belong to `window` (and are not mid-move).
    pub fn owned_by(&self, window: &str) -> Vec<String> {
        let mut v: Vec<String> = self.lock().iter().filter(|(_, e)| e.owner == window).map(|(p, _)| p.clone()).collect();
        v.sort();
        v
    }

    /// Every window that owns a pane other than the main one, for "Move to window".
    pub fn detached_windows(&self) -> Vec<String> {
        let mut v: Vec<String> = self.lock().values().map(|e| e.owner.clone()).filter(|o| o.starts_with(DETACHED_PREFIX)).collect();
        v.sort();
        v.dedup();
        v
    }
}

/// The last `cap` bytes of a terminal's output, and how many bytes there have been in all. The count is the ordering:
/// the bytes handed to a new window end at `total`, and everything after is sent as it arrives, so nothing is missed
/// or repeated.
pub struct Ring {
    buf: VecDeque<u8>,
    cap: usize,
    total: u64,
}

impl Ring {
    pub fn new(cap: usize) -> Self {
        Self { buf: VecDeque::new(), cap, total: 0 }
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.total += bytes.len() as u64;
        if bytes.len() >= self.cap {
            self.buf.clear();
            self.buf.extend(&bytes[bytes.len() - self.cap..]);
            return;
        }
        let over = (self.buf.len() + bytes.len()).saturating_sub(self.cap);
        self.buf.drain(..over);
        self.buf.extend(bytes);
    }

    pub fn snapshot(&self) -> Vec<u8> {
        self.buf.iter().copied().collect()
    }

    pub fn total(&self) -> u64 {
        self.total
    }

    /// Output has been dropped from the front, so a replay does not start at the beginning of the session.
    pub fn truncated(&self) -> bool {
        self.total > self.buf.len() as u64
    }
}

/// Whether the screen a replay ends on is the alternate one (a full-screen program such as vim, htop or tmux is running):
/// the last switch in the output decides. Such a program has to be told to redraw, since its own output may have scrolled
/// out of the ring.
pub fn alt_screen_active(output: &[u8]) -> bool {
    let mut on = false;
    let mut i = 0;
    while i + 3 < output.len() {
        if output[i..].starts_with(b"\x1b[?") {
            // The parameters run to the first byte that ends a control sequence.
            let start = i + 3;
            if let Some(len) = output[start..].iter().position(|b| (0x40..=0x7e).contains(b)) {
                let end = start + len;
                let params = std::str::from_utf8(&output[start..end]).unwrap_or("");
                if params.split(';').any(|p| matches!(p, "47" | "1047" | "1049")) {
                    match output[end] {
                        b'h' => on = true,
                        b'l' => on = false,
                        _ => {}
                    }
                }
                i = end;
            }
        }
        i += 1;
    }
    on
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reg() -> Registry {
        let r = Registry::default();
        r.register("p1", MAIN, json!({"title": "web-01"}));
        r
    }

    #[test]
    fn a_pane_has_one_owner_and_only_the_owner_may_use_it() {
        let r = reg();
        assert_eq!(r.owner("p1").as_deref(), Some(MAIN));
        assert_eq!(r.check("p1", MAIN), Ok(()));
        assert_eq!(r.check("p1", "term-1"), Err(MoveError::NotOwner));
        // a pane that was never registered is not refused
        assert_eq!(r.check("local-shell", "term-1"), Ok(()));
        // reconnecting under the same id keeps the window it is in
        r.register("p1", "term-9", json!({"title": "again"}));
        assert_eq!(r.owner("p1").as_deref(), Some(MAIN));
        assert_eq!(r.info("p1").unwrap()["title"], "again");
    }

    #[test]
    fn a_move_changes_nothing_until_the_new_window_attaches() {
        let r = reg();
        let e = r.begin("p1", MAIN, "term-1").unwrap();
        assert!(e > 0);
        // during the move the old window still owns it, so no keystroke is lost or sent twice
        assert_eq!(r.check("p1", MAIN), Ok(()));
        assert_eq!(r.check("p1", "term-1"), Err(MoveError::NotOwner));
        assert_eq!(r.arriving("term-1"), vec![("p1".to_string(), e)]);
        assert_eq!(r.complete("p1", "term-1"), Ok(MAIN.to_string()));
        assert_eq!(r.check("p1", MAIN), Err(MoveError::NotOwner));
        assert_eq!(r.check("p1", "term-1"), Ok(()));
        assert!(r.arriving("term-1").is_empty());
        assert_eq!(r.detached_windows(), vec!["term-1".to_string()]);
    }

    #[test]
    fn only_one_move_at_a_time_and_only_by_the_owner_to_another_window() {
        let r = reg();
        assert_eq!(r.begin("nope", MAIN, "term-1"), Err(MoveError::Unknown));
        assert_eq!(r.begin("p1", "term-2", "term-1"), Err(MoveError::NotOwner));
        assert_eq!(r.begin("p1", MAIN, MAIN), Err(MoveError::SameWindow));
        r.begin("p1", MAIN, "term-1").unwrap();
        // a second click, or a second window asking, is refused
        assert_eq!(r.begin("p1", MAIN, "term-2"), Err(MoveError::Busy));
        assert_eq!(r.begin("p1", MAIN, "term-1"), Err(MoveError::Busy));
    }

    #[test]
    fn only_the_window_it_is_moving_to_can_complete_it() {
        let r = reg();
        assert_eq!(r.complete("p1", "term-1"), Err(MoveError::NotExpected));
        r.begin("p1", MAIN, "term-1").unwrap();
        assert_eq!(r.complete("p1", "term-2"), Err(MoveError::NotExpected));
        assert_eq!(r.complete("p1", MAIN), Err(MoveError::NotExpected));
        assert_eq!(r.owner("p1").as_deref(), Some(MAIN));
    }

    #[test]
    fn an_aborted_move_leaves_the_pane_where_it_was_and_a_late_abort_cannot_undo_a_newer_move() {
        let r = reg();
        let first = r.begin("p1", MAIN, "term-1").unwrap();
        assert!(r.abort("p1", Some(first)));
        assert_eq!(r.owner("p1").as_deref(), Some(MAIN));
        assert_eq!(r.check("p1", MAIN), Ok(()));
        // it can be tried again, and the stale abort of the first attempt does nothing to the second
        let second = r.begin("p1", MAIN, "term-2").unwrap();
        assert!(!r.abort("p1", Some(first)));
        assert_eq!(r.arriving("term-2").len(), 1);
        assert!(r.abort("p1", Some(second)));
        assert!(!r.abort("p1", None), "nothing is moving");
    }

    #[test]
    fn a_window_that_closes_mid_move_gives_back_what_was_coming_and_what_it_owned() {
        let r = reg();
        r.register("p2", MAIN, json!({}));
        r.register("p3", MAIN, json!({}));
        r.begin("p1", MAIN, "term-1").unwrap();
        r.begin("p2", MAIN, "term-1").unwrap();
        r.complete("p2", "term-1").unwrap();
        // term-1 closes: p1 never arrived (abort it), p2 is there (send it back to the main window)
        for (p, e) in r.arriving("term-1") {
            assert!(r.abort(&p, Some(e)));
        }
        assert_eq!(r.owned_by("term-1"), vec!["p2".to_string()]);
        r.begin("p2", "term-1", MAIN).unwrap();
        r.complete("p2", MAIN).unwrap();
        assert_eq!(r.owned_by(MAIN), vec!["p1".to_string(), "p2".to_string(), "p3".to_string()]);
        assert!(r.detached_windows().is_empty());
    }

    #[test]
    fn forgetting_a_pane_ends_its_ownership_and_any_move() {
        let r = reg();
        r.begin("p1", MAIN, "term-1").unwrap();
        assert!(r.forget("p1"));
        assert!(!r.forget("p1"));
        assert_eq!(r.complete("p1", "term-1"), Err(MoveError::Unknown));
        assert_eq!(r.owner("p1"), None);
    }

    #[test]
    fn the_ring_keeps_the_newest_bytes_and_counts_all_of_them() {
        let mut r = Ring::new(8);
        r.push(b"abcd");
        assert_eq!((r.snapshot(), r.total(), r.truncated()), (b"abcd".to_vec(), 4, false));
        r.push(b"efghij");
        assert_eq!((r.snapshot(), r.total(), r.truncated()), (b"cdefghij".to_vec(), 10, true));
        r.push(b"0123456789ABCDEF");
        assert_eq!(r.snapshot(), b"89ABCDEF".to_vec());
        assert_eq!(r.total(), 26);
    }

    #[test]
    fn it_tells_whether_a_full_screen_program_is_running() {
        assert!(!alt_screen_active(b"ls\r\nfile\r\n"));
        assert!(alt_screen_active(b"before\x1b[?1049h\x1b[2Jvim"));
        assert!(!alt_screen_active(b"\x1b[?1049hvim\x1b[?1049lback at the shell"));
        assert!(alt_screen_active(b"\x1b[?1049h..\x1b[?1049l..\x1b[?1049h"));
        assert!(alt_screen_active(b"\x1b[?1;1049hx"));
        // other private modes do not count
        assert!(!alt_screen_active(b"\x1b[?25l\x1b[?2004h"));
        assert!(alt_screen_active(b"\x1b[?47h"));
    }
}
