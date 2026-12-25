//! MCP access: what the app does with a connection, and the window's commands to approve and revoke.

use sshvault_intel::audit::{Entry, Event};
use sshvault_intel::mcp::{Note, Permission, SessionView, View};
use sshvault_intel::rules::HostFacts;
use tauri::{Emitter, WebviewWindow};

use super::intelligence::{guard, now_ms, record, vault_key};
use super::*;
use crate::intel_mcp::{self, Backend};
use crate::models::Host;

struct AppBackend(AppHandle);

struct Inventory {
    hosts: Vec<Uuid>,
    /// (jump host, host reached through it).
    jumps: Vec<(Uuid, Uuid)>,
}

/// The saved SSH hosts, and which is reached through which.
fn inventory(state: &AppState) -> ApiResult<Inventory> {
    Ok(state.session.with_vault(|v| {
        let groups = crate::keymanager::load_groups(v).unwrap_or_default();
        let hosts: Vec<(Uuid, Host)> = v.list::<Host>(Collection::Hosts)?.records.into_iter().filter_map(|r| Some((r.id, r.data?))).collect();
        let ssh: Vec<&(Uuid, Host)> = hosts.iter().filter(|(_, h)| h.protocol.is_empty() || h.protocol == "ssh").collect();
        let jumps = ssh.iter().filter_map(|(id, h)| Some((crate::keymanager::effective(h, &groups).jump_host_id?, *id))).filter(|(a, b)| a != b).collect();
        Ok(Inventory { hosts: ssh.iter().map(|(id, _)| *id).collect(), jumps })
    })?)
}

fn allowed(state: &AppState) -> bool {
    let s = state.intel.settings();
    s.ai_enabled && s.external_ai_enabled && s.mcp_enabled && state.session.with_vault(|_| Ok(())).is_ok()
}

fn answer(state: &AppState, app: &AppHandle, session: Uuid, line: &str) -> ApiResult<String> {
    if !allowed(state) {
        return Err(ApiError::new("mcp_disabled", "MCP access is off."));
    }
    let settings = state.intel.settings();
    let Inventory { hosts: ids, jumps } = inventory(state)?;
    let now = now_ms();
    let hosts: Vec<(Uuid, HostFacts)> = {
        let collected = state.intel.collected.lock().unwrap_or_else(|p| p.into_inner());
        ids.iter().map(|id| (*id, collected.get(id).map_or_else(HostFacts::default, |c| HostFacts { age_secs: now.saturating_sub(c.at_ms) / 1000, ..c.facts }))).collect()
    };
    let (vault, key) = vault_key(state)?;
    let reply = state
        .intel
        .with_history(vault, &key, false, |history| {
            let view = View { hosts: &hosts, history: settings.history_enabled.then_some(history), jumps: &jumps, shared: settings.shared(), figures: settings.figures() };
            state.intel.sessions.lock().unwrap_or_else(|p| p.into_inner()).handle(session, line, &view, now)
        })
        .map_err(|e| ApiError::new("io", e.to_string()))?;
    if let Some(note) = reply.note {
        let mut entry = Entry::new(now, match note {
            Note::Requested => Event::McpSessionRequested,
            Note::Called(_) => Event::McpToolCall,
            Note::Refused(..) => Event::McpRefused,
        });
        entry.session = Some(session);
        match note {
            Note::Requested => {
                let _ = app.emit_to(crate::terminals::MAIN, "intel:mcp-changed", ());
            }
            Note::Called(tool) => entry.tool = Some(tool.into()),
            Note::Refused(tool, reason) => (entry.tool, entry.reason) = (Some(tool.into()), Some(reason.into())),
        }
        record(state, entry);
    }
    Ok(reply.line)
}

impl Backend for AppBackend {
    fn open(&self, program: &str) -> Option<Uuid> {
        let state = self.0.try_state::<AppState>()?;
        if !allowed(&state) {
            return None;
        }
        let mut sessions = state.intel.sessions.lock().unwrap_or_else(|p| p.into_inner());
        sessions.open(program, now_ms())
    }

    fn line(&self, session: Uuid, line: &str) -> String {
        let Some(state) = self.0.try_state::<AppState>() else { return String::new() };
        // Switched off or locked: nothing to say. The listener is about to go.
        answer(&state, &self.0, session, line).unwrap_or_default()
    }

    fn closed(&self, session: Uuid) {
        let Some(state) = self.0.try_state::<AppState>() else { return };
        state.intel.sessions.lock().unwrap_or_else(|p| p.into_inner()).revoke(session);
        let _ = self.0.emit_to(crate::terminals::MAIN, "intel:mcp-changed", ());
    }
}

/// Make the listener match the settings and the lock. Must run within the async runtime.
pub fn sync(app: &AppHandle, state: &AppState) -> Option<String> {
    if !cfg!(target_os = "linux") || !allowed(state) {
        state.intel.stop_mcp();
        return None;
    }
    let mut server = state.intel.mcp.lock().unwrap_or_else(|p| p.into_inner());
    if server.is_none() {
        match intel_mcp::start(&crate::control::socket_dir(), Arc::new(AppBackend(app.clone()))) {
            Ok(started) => *server = Some(started),
            Err(e) => return Some(e.to_string()),
        }
    }
    None
}

#[derive(Serialize)]
pub struct McpStatus {
    /// False where the adapter cannot be isolated.
    available: bool,
    listening: bool,
    error: Option<String>,
    /// The program a client should start, with the argument `mcp`.
    command: String,
    sessions: Vec<SessionView>,
}

fn status(app: &AppHandle, state: &AppState) -> McpStatus {
    let error = sync(app, state);
    // An AppImage runs from a temporary mount; the file the person has is the one to start.
    let command = std::env::var("APPIMAGE").ok().or_else(|| std::env::current_exe().ok().map(|p| p.display().to_string())).unwrap_or_else(|| "sshvault".into());
    McpStatus {
        available: cfg!(target_os = "linux"),
        listening: state.intel.mcp.lock().unwrap_or_else(|p| p.into_inner()).is_some(),
        error,
        command,
        sessions: state.intel.sessions.lock().unwrap_or_else(|p| p.into_inner()).views(),
    }
}

#[tauri::command]
pub async fn intel_mcp_status(app: AppHandle, state: State<'_, AppState>, window: WebviewWindow) -> ApiResult<McpStatus> {
    guard(&state, &window)?;
    Ok(status(&app, &state))
}

#[tauri::command]
pub async fn intel_mcp_approve(app: AppHandle, state: State<'_, AppState>, window: WebviewWindow, session_id: Uuid, permissions: Vec<Permission>, host_ids: Vec<Uuid>, minutes: u32) -> ApiResult<McpStatus> {
    guard(&state, &window)?;
    if !allowed(&state) {
        return Err(ApiError::new("mcp_disabled", "MCP access is off."));
    }
    let ids = inventory(&state)?.hosts;
    let hosts: Vec<Uuid> = host_ids.into_iter().filter(|id| ids.contains(id)).collect();
    let approved = state.intel.sessions.lock().unwrap_or_else(|p| p.into_inner()).approve(session_id, &permissions, &hosts, minutes, now_ms());
    if !approved {
        return Err(ApiError::new("validation", "Choose at least one permission and one host, for a client that is still connected."));
    }
    let mut entry = Entry::new(now_ms(), Event::McpSessionApproved);
    (entry.session, entry.hosts) = (Some(session_id), hosts.len().min(u16::MAX as usize) as u16);
    record(&state, entry);
    Ok(status(&app, &state))
}

/// Deny a waiting client, or take an approval back. It takes effect on the client's next message.
#[tauri::command]
pub async fn intel_mcp_revoke(app: AppHandle, state: State<'_, AppState>, window: WebviewWindow, session_id: Uuid) -> ApiResult<McpStatus> {
    guard(&state, &window)?;
    if state.intel.sessions.lock().unwrap_or_else(|p| p.into_inner()).revoke(session_id) {
        let mut entry = Entry::new(now_ms(), Event::McpSessionRevoked);
        entry.session = Some(session_id);
        record(&state, entry);
    }
    Ok(status(&app, &state))
}
