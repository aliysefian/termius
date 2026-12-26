//! Infrastructure intelligence and AI: the window's commands. Only the main window may use them, only while the vault
//! is unlocked. No command here lets a model or a provider call anything: an answer is text that comes back.

use std::collections::HashMap;

use sshvault_intel::audit::{Entry, Event};
use sshvault_intel::destination::Destination;
use sshvault_intel::gateway::{Answer, GatewayError, Preview, Question};
use sshvault_intel::rules::{assess, Assessment, HostFacts, Reading};
use sshvault_intel::settings::{Profile, Settings};
use tauri::ipc::Channel;
use tauri::WebviewWindow;
use zeroize::Zeroizing;

use super::*;
use crate::hostmetrics::manager::{HostExec, MetricsError};
use crate::intel_workloads;
use crate::intelligence::{facts, Collected};
use crate::models::{Host, HostGroup, Identity};

const MAX_PROVIDERS: usize = 30;

/// A terminal window that was detached has no business here.
pub(super) fn guard(state: &AppState, window: &WebviewWindow) -> ApiResult<()> {
    if window.label() != crate::terminals::MAIN {
        return Err(ApiError::new("forbidden", "Intelligence is only available in the main window."));
    }
    Ok(state.session.with_vault(|_| Ok(()))?)
}

/// For every command that exists only for AI. Checked before anything else is read.
pub(super) fn ai_guard() -> ApiResult<()> {
    if !crate::intelligence::AI_AVAILABLE {
        return Err(ApiError::new("ai_unavailable", "AI and MCP access are not part of this version."));
    }
    Ok(())
}

pub(super) fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn failed(e: GatewayError) -> ApiError {
    ApiError::new(e.code(), e.to_string())
}

fn io(e: std::io::Error) -> ApiError {
    ApiError::new("io", e.to_string())
}

/// An audit record that cannot be written must not hide what happened, so the error is dropped.
pub(super) fn record(state: &AppState, entry: Entry) {
    let _ = state.intel.audit.append(entry, state.intel.settings().audit_retention_days);
}

#[derive(Serialize)]
pub struct HostReport {
    host_id: Uuid,
    collected_at_ms: u64,
    facts: Figures,
    assessment: Assessment,
    /// Each finding's next step, in the same order as the findings.
    investigations: Vec<&'static str>,
    error: Option<String>,
}

/// The exact figures, for this window only.
#[derive(Serialize)]
pub struct Figures {
    cpu: Option<f64>,
    memory: Option<f64>,
    disk: Option<f64>,
    containers: Option<sshvault_intel::rules::Counts>,
    services: Option<sshvault_intel::rules::Counts>,
}

fn report(host_id: Uuid, c: &Collected) -> HostReport {
    let assessment = assess(&c.facts);
    HostReport {
        host_id,
        collected_at_ms: c.at_ms,
        facts: Figures { cpu: c.facts.cpu_pct, memory: c.facts.memory_pct, disk: c.facts.disk_pct, containers: c.facts.containers, services: c.facts.services },
        investigations: assessment.findings.iter().map(|f| f.rule.investigation()).collect(),
        assessment,
        error: c.error.clone(),
    }
}

fn reports(state: &AppState) -> Vec<HostReport> {
    let collected = state.intel.collected.lock().unwrap_or_else(|p| p.into_inner());
    collected.iter().map(|(id, c)| report(*id, c)).collect()
}

/// What has been collected. Never connects.
#[tauri::command]
pub fn intel_reports(state: State<'_, AppState>, window: WebviewWindow) -> ApiResult<Vec<HostReport>> {
    guard(&state, &window)?;
    Ok(reports(&state))
}

/// Read the chosen hosts with the host metrics engine's fixed read-only script. Only on request: nothing here runs in
/// the background.
#[tauri::command]
pub async fn intel_collect(state: State<'_, AppState>, window: WebviewWindow, host_ids: Vec<Uuid>) -> ApiResult<Vec<HostReport>> {
    guard(&state, &window)?;
    if !state.intel.settings().intelligence_enabled {
        return Err(ApiError::new("intelligence_disabled", "Infrastructure Intelligence is switched off."));
    }
    if host_ids.len() > sshvault_intel::contract::MAX_HOSTS {
        return Err(ApiError::new("validation", "Choose at most 100 hosts."));
    }
    collect(&state, host_ids).await?;
    Ok(reports(&state))
}

/// The open vault's id and key, to seal the snapshot history.
pub(super) fn vault_key(state: &AppState) -> ApiResult<(Uuid, crate::crypto::MasterKey)> {
    Ok(state.session.with_vault(|v| Ok((v.vault_id(), v.master_key().clone())))?)
}

/// Read hosts and keep the result. Shared by the button and the background check.
async fn collect(state: &AppState, host_ids: Vec<Uuid>) -> ApiResult<()> {
    let mut tasks = tokio::task::JoinSet::new();
    for id in host_ids {
        let (metrics, host) = (Arc::clone(&state.hostmetrics), Arc::clone(&state.alert_host));
        tasks.spawn(async move {
            let sample = metrics.sample(id, std::time::Duration::from_secs(10)).await;
            // Only asked of a host that just answered, over the same connection.
            let workloads = match &sample {
                Ok(s) if matches!(s.platform, crate::hostmetrics::model::Platform::Linux) => {
                    host.exec(id, intel_workloads::SCRIPT, std::time::Duration::from_secs(30)).await.ok().map(|out| intel_workloads::parse(&out))
                }
                _ => None,
            };
            (id, sample, workloads.unwrap_or_default())
        });
    }
    while let Some(done) = tasks.join_next().await {
        let Ok((id, result, workloads)) = done else { continue };
        // Locked while we were reading: keep nothing.
        state.session.with_vault(|_| Ok(()))?;
        let at_ms = now_ms();
        let collected = match result {
            Ok(s) => {
                let mut facts = facts(&s, at_ms.saturating_sub(s.taken_at_ms) / 1000);
                (facts.containers, facts.services) = (workloads.containers, workloads.services);
                let error = (!workloads.unreadable.is_empty()).then(|| format!("Could not read {} (no permission, or it did not answer).", workloads.unreadable.join(" and ")));
                Collected { facts, at_ms, error }
            }
            Err(MetricsError::Cancelled) => continue,
            Err(e @ (MetricsError::Exec { .. } | MetricsError::Timeout)) => Collected { facts: HostFacts { reading: Reading::Unreachable, ..Default::default() }, at_ms, error: Some(e.to_string()) },
            Err(e) => Collected { facts: HostFacts::default(), at_ms, error: Some(e.to_string()) },
        };
        let mut collected = collected;
        let settings = state.intel.settings();
        let (vault, key) = vault_key(state)?;
        let kept = state.intel.with_history(vault, &key, settings.history_enabled, |h| {
            collected.facts.disk_growth_pct = h.disk_growth(id, at_ms, collected.facts.disk_pct);
            if settings.history_enabled {
                h.push(id, at_ms, collected.facts, settings.history_retention_days);
            }
        });
        kept.map_err(io)?;
        state.intel.collected.lock().unwrap_or_else(|p| p.into_inner()).insert(id, collected);
    }
    Ok(())
}

/// Check the monitored hosts if they are due. Called about twice a minute; does nothing unless monitoring is switched
/// on and the vault is open.
pub async fn background(state: &AppState, last: &mut Option<std::time::Instant>) {
    let s = state.intel.settings();
    let every = u64::from(s.monitor_interval_minutes) * 60;
    if !s.intelligence_enabled || every == 0 || s.monitored_hosts.is_empty() || state.session.with_vault(|_| Ok(())).is_err() {
        *last = None;
        return;
    }
    if last.is_some_and(|t| t.elapsed().as_secs() < every) {
        return;
    }
    *last = Some(std::time::Instant::now());
    // A failure is recorded per host; a lock while reading just ends the round.
    let _ = collect(state, s.monitored_hosts).await;
}

#[derive(Serialize)]
pub struct Timeline {
    events: Vec<sshvault_intel::history::Event>,
    snapshots: usize,
}

#[tauri::command]
pub fn intel_timeline(state: State<'_, AppState>, window: WebviewWindow, hours: u32) -> ApiResult<Timeline> {
    guard(&state, &window)?;
    let (vault, key) = vault_key(&state)?;
    let since = now_ms().saturating_sub(u64::from(hours.clamp(1, 24 * 365)) * 3_600_000);
    state
        .intel
        .with_history(vault, &key, false, |h| Timeline { events: h.events(since), snapshots: h.latest().map(|(id, _)| h.points(id).iter().filter(|p| p.at_ms >= since).count()).sum() })
        .map_err(io)
}

#[derive(Serialize)]
pub struct Comparison {
    then: Option<sshvault_intel::history::Point>,
    now: Option<sshvault_intel::history::Point>,
}

/// A host's newest snapshot beside the one from `hours` earlier.
#[tauri::command]
pub fn intel_compare(state: State<'_, AppState>, window: WebviewWindow, host_id: Uuid, hours: u32) -> ApiResult<Comparison> {
    guard(&state, &window)?;
    let (vault, key) = vault_key(&state)?;
    state
        .intel
        .with_history(vault, &key, false, |h| {
            let now = h.points(host_id).last().copied();
            let then = now.and_then(|n| h.at(host_id, n.at_ms.saturating_sub(u64::from(hours.clamp(1, 24 * 365)) * 3_600_000)));
            Comparison { then, now }
        })
        .map_err(io)
}

#[tauri::command]
pub fn intel_history_clear(state: State<'_, AppState>, window: WebviewWindow) -> ApiResult<()> {
    guard(&state, &window)?;
    let (vault, key) = vault_key(&state)?;
    state.intel.with_history(vault, &key, true, |h| *h = Default::default()).map_err(io)
}

#[derive(Serialize)]
pub struct SettingsView {
    /// False in a build without AI: the window then shows no AI or MCP controls.
    ai_available: bool,
    settings: Settings,
    /// Whether a key is saved for each provider's current address. Keys never come back to the window.
    has_key: HashMap<Uuid, bool>,
}

async fn view(state: &AppState) -> SettingsView {
    let settings = state.intel.settings();
    let (gateway, providers) = (Arc::clone(&state.intel.gateway), settings.providers.clone());
    // Keychain calls block.
    let has_key = tauri::async_runtime::spawn_blocking(move || providers.iter().map(|p| (p.id, gateway.has_key(p))).collect()).await.unwrap_or_default();
    SettingsView { ai_available: crate::intelligence::AI_AVAILABLE, settings, has_key }
}

#[tauri::command]
pub async fn intel_settings(state: State<'_, AppState>, window: WebviewWindow) -> ApiResult<SettingsView> {
    guard(&state, &window)?;
    Ok(view(&state).await)
}

/// Whether two profiles send to the same place in the same way.
fn same_destination(a: &Profile, b: &Profile) -> bool {
    a.base_url == b.base_url && a.api_mode == b.api_mode && a.kind == b.kind
}

/// Check and tidy settings from the window. `reviewed` is never taken from it.
fn accept(mut new: Settings, old: &Settings) -> ApiResult<Settings> {
    let invalid = |m: String| ApiError::new("validation", m);
    if new.providers.len() > MAX_PROVIDERS {
        return Err(invalid(format!("At most {MAX_PROVIDERS} providers.")));
    }
    let mut ids = std::collections::HashSet::new();
    for p in &mut new.providers {
        p.name = p.name.trim().chars().take(80).collect();
        p.model = p.model.trim().to_string();
        p.base_url = p.base_url.trim().to_string();
        if p.name.is_empty() || !ids.insert(p.id) {
            return Err(invalid("Every provider needs a name.".into()));
        }
        if p.model.len() > 200 || p.model.chars().any(char::is_control) {
            return Err(invalid(format!("{}: that model ID is not valid.", p.name)));
        }
        Destination::of(p).map_err(|e| invalid(format!("{}: {e}", p.name)))?;
        p.timeout_secs = p.timeout_secs.clamp(5, 600);
        p.max_response_tokens = p.max_response_tokens.clamp(16, 32_000);
        p.reviewed = old.profile(p.id).is_some_and(|o| o.reviewed && same_destination(o, p));
    }
    new.default_provider = new.default_provider.filter(|d| ids.contains(d));
    new.requests_per_minute = new.requests_per_minute.clamp(1, 60);
    new.audit_retention_days = new.audit_retention_days.clamp(1, 365);
    new.history_retention_days = new.history_retention_days.clamp(1, 90);
    if new.monitor_interval_minutes != 0 {
        new.monitor_interval_minutes = new.monitor_interval_minutes.clamp(5, 1440);
    }
    new.monitored_hosts.truncate(sshvault_intel::contract::MAX_HOSTS);
    Ok(new)
}

#[tauri::command]
pub async fn intel_settings_save(app: AppHandle, state: State<'_, AppState>, window: WebviewWindow, settings: Settings) -> ApiResult<SettingsView> {
    guard(&state, &window)?;
    let old = state.intel.settings();
    let new = accept(settings, &old)?;
    let (was_on, is_on) = (old.ai_enabled, new.ai_enabled);
    let removed: Vec<Uuid> = old.providers.iter().map(|p| p.id).filter(|id| new.profile(*id).is_none()).collect();
    state.intel.store(new).map_err(io)?;
    // Switching MCP, AI or external AI off stops the listener and revokes every session now.
    super::intelligence_mcp::sync(&app, &state);
    // Anything prepared or running was allowed under the old settings.
    state.intel.gateway.revoke_prepared();
    for id in removed {
        let gateway = Arc::clone(&state.intel.gateway);
        tauri::async_runtime::spawn_blocking(move || gateway.delete_key(id)).await.map_err(|e| ApiError::new("keychain", e.to_string()))?.map_err(failed)?;
    }
    if was_on != is_on {
        record(&state, Entry::new(now_ms(), if is_on { Event::AiEnabled } else { Event::AiDisabled }));
    }
    Ok(view(&state).await)
}

/// Write-only: there is no command that reads a key back.
#[tauri::command]
pub async fn intel_set_key(state: State<'_, AppState>, window: WebviewWindow, provider_id: Uuid, key: Option<String>) -> ApiResult<SettingsView> {
    ai_guard()?;
    let key = key.map(Zeroizing::new);
    guard(&state, &window)?;
    let settings = state.intel.settings();
    let profile = settings.profile(provider_id).cloned().ok_or_else(|| failed(GatewayError::UnknownProvider))?;
    let gateway = Arc::clone(&state.intel.gateway);
    tauri::async_runtime::spawn_blocking(move || match key {
        Some(k) if !k.trim().is_empty() => gateway.set_key(&profile, Zeroizing::new(k.trim().to_string())),
        _ => gateway.delete_key(profile.id),
    })
    .await
    .map_err(|e| ApiError::new("keychain", e.to_string()))?
    .map_err(failed)?;
    Ok(view(&state).await)
}

/// The provider's model list; also the connection test. Carries no data about any host.
#[tauri::command]
pub async fn intel_models(state: State<'_, AppState>, window: WebviewWindow, provider_id: Uuid) -> ApiResult<Vec<String>> {
    ai_guard()?;
    guard(&state, &window)?;
    let started = std::time::Instant::now();
    let result = state.intel.gateway.list_models(&state.intel.settings(), provider_id).await;
    let mut entry = Entry::new(now_ms(), Event::ModelsListed);
    entry.provider_id = Some(provider_id);
    entry.duration_ms = started.elapsed().as_millis() as u64;
    entry.reason = result.as_ref().err().map(|e| e.code().to_string());
    record(&state, entry);
    result.map_err(failed)
}

/// Saved names, addresses and usernames, only to refuse a question that mentions one.
fn identities(state: &AppState) -> ApiResult<Vec<String>> {
    Ok(state.session.with_vault(|v| {
        let mut out = Vec::new();
        for h in v.list::<Host>(Collection::Hosts)?.records {
            if let Some(d) = h.data {
                out.extend([d.label, d.hostname]);
            }
        }
        for i in v.list::<Identity>(Collection::Identities)?.records {
            if let Some(d) = i.data {
                out.extend([d.label, d.username]);
            }
        }
        for g in v.list::<HostGroup>(Collection::Groups)?.records {
            if let Some(d) = g.data {
                out.push(d.path);
            }
        }
        Ok(out)
    })?)
}

/// Check and build a request and show it. Nothing is sent.
#[tauri::command]
pub fn intel_prepare(state: State<'_, AppState>, window: WebviewWindow, provider_id: Uuid, host_ids: Vec<Uuid>, question: Question) -> ApiResult<Preview> {
    ai_guard()?;
    guard(&state, &window)?;
    let names = identities(&state)?;
    let hosts: Vec<(Uuid, HostFacts)> = {
        let collected = state.intel.collected.lock().unwrap_or_else(|p| p.into_inner());
        let now = now_ms();
        host_ids.iter().filter_map(|id| collected.get(id).map(|c| (*id, HostFacts { age_secs: now.saturating_sub(c.at_ms) / 1000, ..c.facts }))).collect()
    };
    let result = state.intel.gateway.prepare(&state.intel.settings(), provider_id, &hosts, &question, &names);
    let mut entry = Entry::new(now_ms(), if result.is_ok() { Event::RequestPrepared } else { Event::RequestBlocked });
    entry.provider_id = Some(provider_id);
    entry.hosts = hosts.len() as u16;
    entry.reason = result.as_ref().err().map(|e| e.code().to_string());
    record(&state, entry);
    result.map_err(failed)
}

/// Send what `intel_prepare` showed, by id. `on_text` receives the answer as it arrives.
#[tauri::command]
pub async fn intel_send(state: State<'_, AppState>, window: WebviewWindow, id: Uuid, approved: bool, on_text: Channel<String>) -> ApiResult<Answer> {
    ai_guard()?;
    guard(&state, &window)?;
    let settings = state.intel.settings();
    let midnight = now_ms() / 86_400_000 * 86_400_000;
    let used = state.intel.audit.tokens_since(midnight);
    let (info, result) = state.intel.gateway.send(&settings, id, approved, used, &|piece| {
        let _ = on_text.send(piece.to_string());
    })
    .await;
    let mut entry = Entry::new(now_ms(), match &result {
        Ok(_) => Event::RequestSent,
        // Something may have left this computer. Every other error is a refusal made here, before sending.
        Err(GatewayError::Provider(_) | GatewayError::Cancelled | GatewayError::KeyEchoed) => Event::RequestFailed,
        Err(_) => Event::RequestBlocked,
    });
    entry.reason = result.as_ref().err().map(|e| e.code().to_string());
    if let Some(info) = &info {
        entry.provider_id = Some(info.provider_id);
        entry.model = Some(info.model.clone());
        entry.hosts = info.hosts;
    }
    if let Ok(answer) = &result {
        entry.duration_ms = answer.duration_ms;
        entry.input_tokens = answer.usage.input_tokens;
        entry.output_tokens = answer.usage.output_tokens;
        // The person has now approved a payload for this destination.
        let mut current = state.intel.settings();
        if let Some(p) = info.as_ref().and_then(|i| current.providers.iter_mut().find(|p| p.id == i.provider_id && !p.reviewed)) {
            p.reviewed = true;
            state.intel.store(current).map_err(io)?;
        }
    }
    record(&state, entry);
    result.map_err(failed)
}

#[tauri::command]
pub fn intel_cancel(state: State<'_, AppState>, window: WebviewWindow) -> ApiResult<()> {
    guard(&state, &window)?;
    state.intel.gateway.cancel();
    Ok(())
}

#[tauri::command]
pub fn intel_audit(state: State<'_, AppState>, window: WebviewWindow) -> ApiResult<Vec<Entry>> {
    guard(&state, &window)?;
    let mut entries = state.intel.audit.entries();
    entries.reverse();
    Ok(entries)
}

#[tauri::command]
pub fn intel_audit_clear(state: State<'_, AppState>, window: WebviewWindow) -> ApiResult<()> {
    guard(&state, &window)?;
    state.intel.audit.clear().map_err(io)
}
