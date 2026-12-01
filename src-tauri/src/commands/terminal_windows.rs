//! Detached terminal windows: moving a terminal between SSHVault windows without touching its SSH session.
//!
//! The session (connection, shell, anything running in it) is in the `SshManager` and does not know about windows. A
//! window only holds the channel the output goes down and the right to type; moving a terminal hands those over (see
//! `terminals.rs` for the rules). The window that takes it over is given the output so far from a bounded ring, in order,
//! in the same step as the switch, so nothing is lost or shown twice.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent};

use super::*;
use crate::terminals::{alt_screen_active, MoveError, Registry, Ring, DETACHED_PREFIX, MAIN, RING_BYTES};

pub const EVENT_INCOMING: &str = "terminal:incoming";
pub const EVENT_MOVED: &str = "terminal:moved";
pub const EVENT_MOVE_FAILED: &str = "terminal:move-failed";

/// A move that is not answered in this long is given up, so a window that never loads cannot hold a terminal.
const MOVE_TIMEOUT: Duration = Duration::from_secs(20);
/// Replay goes out in pieces this size.
const REPLAY_CHUNK: usize = 64 * 1024;

/// A terminal's output: where it is sent now, and the last of it kept for the next window.
pub struct PaneOut {
    inner: Mutex<OutInner>,
}

struct OutInner {
    channel: Channel<InvokeResponseBody>,
    ring: Ring,
    /// The last thing the session said about itself, for a window that takes over after it was said.
    status: Option<crate::ssh::SessionStatus>,
}

/// What a window that has just taken a terminal over needs to know.
#[derive(Debug, Clone, Serialize)]
pub struct Attached {
    /// All output so far was `total` bytes; `replayed` of them (the newest) were just sent.
    pub total: u64,
    pub replayed: u64,
    /// Older output was dropped from the front, so the screen may not start at the top of the session.
    pub truncated: bool,
    /// A full-screen program (vim, htop, tmux) is on screen: ask it to redraw.
    pub alt_screen: bool,
    /// What the session last reported (connecting, connected, ended…), so the new window does not have to guess.
    pub status: Option<crate::ssh::SessionStatus>,
}

impl PaneOut {
    pub fn new(channel: Channel<InvokeResponseBody>) -> Self {
        Self { inner: Mutex::new(OutInner { channel, ring: Ring::new(RING_BYTES), status: None }) }
    }

    /// Output from the shell: kept, and sent to whichever window has the terminal.
    pub fn send(&self, bytes: &[u8]) {
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        g.ring.push(bytes);
        let _ = g.channel.send(InvokeResponseBody::Raw(bytes.to_vec()));
    }

    pub fn set_status(&self, status: crate::ssh::SessionStatus) {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).status = Some(status);
    }

    /// Send what is kept to `channel`, then make it the one new output goes to, all under one lock: nothing that
    /// arrives meanwhile is missed, and nothing is sent to both.
    pub fn attach(&self, channel: Channel<InvokeResponseBody>) -> Attached {
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let snap = g.ring.snapshot();
        for chunk in snap.chunks(REPLAY_CHUNK) {
            let _ = channel.send(InvokeResponseBody::Raw(chunk.to_vec()));
        }
        let out = Attached { total: g.ring.total(), replayed: snap.len() as u64, truncated: g.ring.truncated(), alt_screen: alt_screen_active(&snap), status: g.status.clone() };
        g.channel = channel;
        out
    }
}

/// Who owns each terminal, and where its output goes.
#[derive(Default)]
pub struct Hub {
    pub registry: Registry,
    outputs: Mutex<HashMap<String, Arc<PaneOut>>>,
    /// Set once the app is running, so locking can close the detached windows too.
    app: Mutex<Option<AppHandle>>,
}

impl Hub {
    pub fn add(&self, pane: &str, out: Arc<PaneOut>) {
        self.outputs.lock().unwrap_or_else(|p| p.into_inner()).insert(pane.to_string(), out);
    }
    fn out(&self, pane: &str) -> Option<Arc<PaneOut>> {
        self.outputs.lock().unwrap_or_else(|p| p.into_inner()).get(pane).cloned()
    }
    pub fn forget(&self, pane: &str) {
        self.registry.forget(pane);
        self.outputs.lock().unwrap_or_else(|p| p.into_inner()).remove(pane);
    }
    pub fn set_app(&self, app: AppHandle) {
        *self.app.lock().unwrap_or_else(|p| p.into_inner()) = Some(app);
    }

    /// The vault was locked or the app is quitting: every session is gone, so the detached windows have nothing to show
    /// and are closed, and nothing is left owned.
    pub fn clear(&self) {
        // Ownership first, so closing the windows below finds nothing to hand back: after a lock there are no sessions.
        self.outputs.lock().unwrap_or_else(|p| p.into_inner()).clear();
        for w in self.registry.detached_windows().into_iter().chain([MAIN.to_string()]) {
            for p in self.registry.owned_by(&w) {
                self.registry.forget(&p);
            }
        }
        if let Some(app) = self.app.lock().unwrap_or_else(|p| p.into_inner()).clone() {
            for (label, w) in app.webview_windows() {
                if label.starts_with(DETACHED_PREFIX) {
                    let _ = w.destroy();
                }
            }
        }
    }
}

fn err(e: MoveError) -> ApiError {
    let code = match e {
        MoveError::Unknown => "terminal_unknown",
        MoveError::NotOwner => "terminal_not_owner",
        MoveError::Busy => "terminal_busy",
        MoveError::NotExpected => "terminal_not_expected",
        MoveError::SameWindow => "terminal_same_window",
    };
    ApiError::new(code, e.to_string())
}

/// What a window is told about a terminal arriving. `window` is who it is for: every window's `listen()` hears every
/// event whatever it was emitted to (Tauri delivers an `EventTarget::Any` listener everything), so a window must check
/// that an event is addressed to it before acting on it, or it acts on other windows' terminals.
#[derive(Debug, Clone, Serialize)]
pub struct Incoming {
    pub pane_id: String,
    pub info: serde_json::Value,
    pub window: String,
}

/// A structured trace of the move lifecycle for finding where one goes wrong: `SSHVAULT_TRACE_WINDOWS=1`. It names
/// windows, panes and states only, never anything typed or printed in a terminal, and nothing about credentials.
fn trace(event: &str, fields: &[(&str, &str)]) {
    if std::env::var_os("SSHVAULT_TRACE_WINDOWS").is_none() {
        return;
    }
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let body: Vec<String> = fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
    eprintln!("[DETACH] t={at} {event} {}", body.join(" "));
}

#[derive(Debug, Clone, Serialize)]
pub struct Started {
    /// The window the terminal is going to.
    pub to: String,
}

/// Give up a move that was not completed, and tell the window that still has the terminal.
fn give_up(app: &AppHandle, pane: &str, epoch: u64, reason: &str) {
    let hub = &app.state::<AppState>().terminals;
    let from = hub.registry.owner(pane);
    if hub.registry.abort(pane, Some(epoch)) {
        if let Some(from) = from {
            trace("move-failed", &[("pane", pane), ("to", &from), ("reason", reason)]);
            let _ = app.emit_to(from.clone(), EVENT_MOVE_FAILED, serde_json::json!({ "pane_id": pane, "reason": reason, "window": from }));
        }
    }
}

fn watch_move(app: &AppHandle, pane: String, epoch: u64) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(MOVE_TIMEOUT).await;
        give_up(&app, &pane, epoch, "the other window did not take the terminal over in time");
    });
}

/// The most detached windows at once.
const MAX_DETACHED: usize = 16;

/// The lowest `term-N` not in use. Labels are reused, so the window-state plugin keeps one saved position per slot and
/// the file does not grow with every window that was ever opened.
pub fn free_label(open: &[String]) -> Option<String> {
    (1..=MAX_DETACHED).map(|n| format!("{DETACHED_PREFIX}{n}")).find(|l| !open.contains(l))
}

/// Move a terminal to another window: an existing one (`to`), or a new one (`to` empty). The terminal stays where it
/// is, and keeps working there, until the other window has it; if that fails, it never left.
#[tauri::command]
pub async fn terminal_move(app: AppHandle, window: Window, state: State<'_, AppState>, pane_id: String, to: Option<String>, title: String, info: serde_json::Value) -> ApiResult<Started> {
    let hub = &state.terminals;
    let from = window.label().to_string();
    // The page says what the new window should draw; the owner is the one asking, as Tauri names it.
    hub.registry.check(&pane_id, &from).map_err(err)?;
    let info = serde_json::json!({ "title": title, "pane": info });
    hub.registry.register(&pane_id, &from, info.clone());
    let create = to.as_deref().is_none_or(str::is_empty);
    let target = if create {
        let open: Vec<String> = app.webview_windows().into_keys().chain(hub.registry.detached_windows()).collect();
        free_label(&open).ok_or_else(|| ApiError::new("terminal_window", format!("{MAX_DETACHED} detached windows are open; close one first")))?
    } else {
        to.unwrap_or_default()
    };
    if !create && app.get_webview_window(&target).is_none() {
        return Err(ApiError::new("terminal_no_window", "that window is not open any more"));
    }
    let epoch = hub.registry.begin(&pane_id, &from, &target).map_err(err)?;
    trace("begin", &[("pane", &pane_id), ("from", &from), ("to", &target), ("epoch", &epoch.to_string())]);
    if create {
        let url = WebviewUrl::App(format!("detached?window={target}").into());
        let built = WebviewWindowBuilder::new(&app, &target, url).title(format!("SSHVault — {title}")).inner_size(980.0, 640.0).min_inner_size(420.0, 280.0).build();
        if let Err(e) = built {
            // The window could not be made: the terminal never left, and nothing is left half-done.
            hub.registry.abort(&pane_id, Some(epoch));
            return Err(ApiError::new("terminal_window", format!("could not open a window: {e}")));
        }
    } else {
        let _ = app.emit_to(target.clone(), EVENT_INCOMING, Incoming { pane_id: pane_id.clone(), info, window: target.clone() });
        if let Some(w) = app.get_webview_window(&target) {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
    }
    trace("window-created", &[("pane", &pane_id), ("window", &target)]);
    watch_move(&app, pane_id, epoch);
    Ok(Started { to: target })
}

/// What is on its way to this window (a new window asks when it has loaded, so it cannot miss the announcement).
#[tauri::command]
pub fn terminal_incoming(window: Window, state: State<'_, AppState>) -> Vec<Incoming> {
    let hub = &state.terminals;
    let me = window.label().to_string();
    hub.registry.arriving(&me).into_iter().map(|(p, _)| Incoming { info: hub.registry.info(&p).unwrap_or_default(), pane_id: p, window: me.clone() }).collect()
}

/// This window takes the terminal: if it was on its way here it becomes the owner, and either way the output goes to
/// `on_data` from now on, after what is kept of it (so a window that reloads gets its screen back too).
#[tauri::command]
pub fn terminal_attach(app: AppHandle, window: Window, state: State<'_, AppState>, pane_id: String, on_data: Channel<InvokeResponseBody>) -> ApiResult<Attached> {
    let hub = &state.terminals;
    let me = window.label().to_string();
    let out = hub.out(&pane_id).ok_or_else(|| err(MoveError::Unknown))?;
    let from = match hub.registry.complete(&pane_id, &me) {
        Ok(from) => Some(from),
        // Already the owner: a reload of the page, or the first attach by the window that opened it.
        Err(MoveError::NotExpected) if hub.registry.owner(&pane_id).as_deref() == Some(me.as_str()) => None,
        Err(e) => return Err(err(e)),
    };
    let attached = out.attach(on_data);
    if let Some(from) = from {
        trace("attached", &[("pane", &pane_id), ("window", &me), ("left", &from)]);
        let _ = app.emit_to(from.clone(), EVENT_MOVED, serde_json::json!({ "pane_id": pane_id, "to": me, "window": from }));
    }
    Ok(attached)
}

/// The window that was to take a terminal could not (its page failed to start): the terminal stays where it was.
#[tauri::command]
pub fn terminal_abort(app: AppHandle, window: Window, state: State<'_, AppState>, pane_id: String, reason: String) {
    let me = window.label().to_string();
    for (p, epoch) in state.terminals.registry.arriving(&me) {
        if p == pane_id {
            give_up(&app, &p, epoch, &reason);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WindowInfo {
    pub label: String,
    pub title: String,
}

/// The windows a terminal can be moved to, other than the one asking.
#[tauri::command]
pub fn terminal_windows(app: AppHandle, window: Window) -> Vec<WindowInfo> {
    let mut v: Vec<WindowInfo> = app
        .webview_windows()
        .into_iter()
        .filter(|(l, _)| (l == MAIN || l.starts_with(DETACHED_PREFIX)) && l.as_str() != window.label())
        .map(|(l, w)| WindowInfo { title: w.title().unwrap_or_default(), label: l })
        .collect();
    v.sort_by(|a, b| a.label.cmp(&b.label));
    v
}

/// How many terminals are in windows other than the main one, for the question before the app quits.
#[tauri::command]
pub fn terminal_detached_count(state: State<'_, AppState>) -> usize {
    state.terminals.registry.detached_windows().iter().map(|w| state.terminals.registry.owned_by(w).len()).sum()
}

/// Closing a detached window sends its terminals back to the main window; the window closes when they have arrived.
/// The session is never ended by closing a window. If the main window is gone there is nowhere to send them, so the
/// sessions are ended cleanly rather than left running with no window.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let label = window.label().to_string();
    if !label.starts_with(DETACHED_PREFIX) {
        return;
    }
    let app = window.app_handle().clone();
    let hub = &app.state::<AppState>().terminals;
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            let owned = hub.registry.owned_by(&label);
            if owned.is_empty() {
                return;
            }
            if app.get_webview_window(MAIN).is_none() {
                return;
            }
            api.prevent_close();
            super::tray::show_main(&app);
            for pane in owned {
                if let Ok(epoch) = hub.registry.begin(&pane, &label, MAIN) {
                    let info = hub.registry.info(&pane).unwrap_or_default();
                    trace("close-returns-to-main", &[("pane", &pane), ("window", &label)]);
                    let _ = app.emit_to(MAIN, EVENT_INCOMING, Incoming { pane_id: pane.clone(), info, window: MAIN.to_string() });
                    watch_move(&app, pane, epoch);
                }
            }
        }
        WindowEvent::Destroyed => {
            trace("window-destroyed", &[("window", &label), ("owned", &hub.registry.owned_by(&label).join(","))]);
            // Whatever was on its way here never arrived: it stays where it was.
            for (pane, epoch) in hub.registry.arriving(&label) {
                give_up(&app, &pane, epoch, "the window closed before it took the terminal over");
            }
            // Whatever it still owns has no window. A window can be destroyed without having been asked to close (a bug in
            // its page, the system), and that must not end a session: the terminal goes back to the main window. Only with
            // no main window to take it is the session ended cleanly, so none is left running with nowhere to show.
            let orphans = hub.registry.owned_by(&label);
            if orphans.is_empty() {
                return;
            }
            if app.get_webview_window(MAIN).is_some() {
                for pane in orphans {
                    if let Ok(epoch) = hub.registry.begin(&pane, &label, MAIN) {
                        trace("destroyed-returns-to-main", &[("pane", &pane), ("window", &label)]);
                        let info = hub.registry.info(&pane).unwrap_or_default();
                        let _ = app.emit_to(MAIN, EVENT_INCOMING, Incoming { pane_id: pane.clone(), info, window: MAIN.to_string() });
                        watch_move(&app, pane, epoch);
                    }
                }
            } else {
                tauri::async_runtime::spawn(async move {
                    let state = app.state::<AppState>();
                    for pane in orphans {
                        state.ssh.disconnect(&pane).await;
                        state.terminals.forget(&pane);
                    }
                });
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sink() -> (Channel<InvokeResponseBody>, Arc<Mutex<Vec<u8>>>) {
        let got = Arc::new(Mutex::new(Vec::new()));
        let g = got.clone();
        let ch = Channel::new(move |body| {
            if let InvokeResponseBody::Raw(b) = body {
                g.lock().unwrap().extend(b);
            }
            Ok(())
        });
        (ch, got)
    }

    #[test]
    fn the_window_that_takes_over_gets_everything_so_far_and_then_only_what_comes_after() {
        let (old, old_got) = sink();
        let out = PaneOut::new(old);
        out.send(b"one ");
        out.send(b"two ");
        let (new, new_got) = sink();
        let a = out.attach(new);
        assert_eq!((a.total, a.replayed, a.truncated, a.alt_screen), (8, 8, false, false));
        out.send(b"three");
        // the old window saw only what came before the switch; the new one has all of it, once, in order
        assert_eq!(old_got.lock().unwrap().as_slice(), b"one two ");
        assert_eq!(new_got.lock().unwrap().as_slice(), b"one two three");
    }

    #[test]
    fn output_arriving_while_the_switch_happens_is_neither_lost_nor_shown_twice() {
        let (old, old_got) = sink();
        let out = Arc::new(PaneOut::new(old));
        let writer = {
            let out = out.clone();
            std::thread::spawn(move || {
                for i in 0..2000u32 {
                    out.send(format!("{i}\n").as_bytes());
                }
            })
        };
        let (new, new_got) = sink();
        std::thread::yield_now();
        let a = out.attach(new);
        writer.join().unwrap();
        let expected: String = (0..2000u32).map(|i| format!("{i}\n")).collect();
        assert!(!a.truncated);
        assert_eq!(String::from_utf8(new_got.lock().unwrap().clone()).unwrap(), expected, "the new window has the whole stream exactly once");
        let old_part = old_got.lock().unwrap().clone();
        assert!(expected.as_bytes().starts_with(&old_part), "the old window saw a prefix and then nothing");
    }

    #[test]
    fn a_full_screen_program_and_the_session_status_are_reported_to_the_new_window() {
        let (old, _) = sink();
        let out = PaneOut::new(old);
        out.send(b"$ vim\r\n\x1b[?1049h\x1b[2J");
        out.set_status(crate::ssh::SessionStatus::Connected);
        let (new, _) = sink();
        let a = out.attach(new);
        assert!(a.alt_screen);
        assert!(matches!(a.status, Some(crate::ssh::SessionStatus::Connected)));
    }

    #[test]
    fn what_is_kept_is_bounded_and_the_new_window_is_told_when_the_start_is_missing() {
        let (old, _) = sink();
        let out = PaneOut::new(old);
        let chunk = vec![b'x'; 1024 * 1024];
        for _ in 0..4 {
            out.send(&chunk);
        }
        let (new, got) = sink();
        let a = out.attach(new);
        assert_eq!(a.total, 4 * 1024 * 1024);
        assert_eq!(a.replayed as usize, RING_BYTES);
        assert!(a.truncated);
        assert_eq!(got.lock().unwrap().len(), RING_BYTES);
    }

    #[test]
    fn detached_windows_reuse_the_lowest_free_label_and_stop_at_the_limit() {
        assert_eq!(free_label(&[]).as_deref(), Some("term-1"));
        assert_eq!(free_label(&["main".into(), "term-1".into(), "term-3".into()]).as_deref(), Some("term-2"));
        let all: Vec<String> = (1..=MAX_DETACHED).map(|n| format!("term-{n}")).collect();
        assert_eq!(free_label(&all), None);
    }
}
