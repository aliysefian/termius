//! Local services: save a definition, start and stop it, look at what it received.
//!
//! The window only ever names a saved service by id: what to run comes from the vault, never from the request.

use super::*;
use crate::localservices::{Entry, EntrySummary, LocalServiceDef, ServiceRuntime};

pub const EVENT_SERVICE_STATUS: &str = "localservice:status";

#[derive(Debug, Clone, Serialize)]
pub struct ServiceStatusEvent {
    pub id: Uuid,
    pub runtime: ServiceRuntime,
}

struct EventSink(AppHandle);
impl crate::localservices::ServiceSink for EventSink {
    fn status(&self, id: Uuid, runtime: &ServiceRuntime) {
        let _ = self.0.emit(EVENT_SERVICE_STATUS, ServiceStatusEvent { id, runtime: runtime.clone() });
    }
}

impl From<crate::localservices::ServiceError> for ApiError {
    fn from(e: crate::localservices::ServiceError) -> Self {
        use crate::localservices::ServiceError as E;
        let code = match &e {
            E::Invalid(_) => "validation",
            E::AlreadyRunning => "already_running",
            E::TooMany => "too_many",
            E::Start(_) => "service_start",
        };
        ApiError::new(code, e.to_string())
    }
}

#[tauri::command]
pub fn list_local_services(state: State<'_, AppState>) -> ApiResult<Vec<Record<LocalServiceDef>>> {
    list_records(&state, Collection::LocalServices)
}

#[tauri::command]
pub fn save_local_service(state: State<'_, AppState>, id: Option<Uuid>, base_rev: Option<u64>, def: LocalServiceDef) -> ApiResult<Record<LocalServiceDef>> {
    crate::localservices::validate(&def).map_err(|e| ApiError::new("validation", e))?;
    save_record(&state, Collection::LocalServices, id, base_rev, def)
}

#[tauri::command]
pub async fn delete_local_service(state: State<'_, AppState>, id: Uuid, base_rev: Option<u64>) -> ApiResult<()> {
    check_unchanged(&state, Collection::LocalServices, id, base_rev)?;
    state.services.stop_and_wait(id, std::time::Duration::from_secs(5)).await;
    state.services.forget(id);
    delete_record(&state, Collection::LocalServices, id, None)
}

async fn start_saved(app: AppHandle, state: &AppState, id: Uuid) -> ApiResult<()> {
    let def = state
        .session
        .with_vault(|v| v.get::<LocalServiceDef>(Collection::LocalServices, id))?
        .data
        .ok_or_else(|| ApiError::new("not_found", "service has no data"))?;
    state.services.start(id, def, Arc::new(EventSink(app))).await?;
    Ok(())
}

#[tauri::command]
pub async fn local_service_start(app: AppHandle, state: State<'_, AppState>, id: Uuid) -> ApiResult<()> {
    start_saved(app, &state, id).await
}

#[tauri::command]
pub async fn local_service_stop(state: State<'_, AppState>, id: Uuid) -> ApiResult<()> {
    state.services.stop_and_wait(id, std::time::Duration::from_secs(5)).await;
    Ok(())
}

/// Stop, wait until the port is really free, and start again.
#[tauri::command]
pub async fn local_service_restart(app: AppHandle, state: State<'_, AppState>, id: Uuid) -> ApiResult<()> {
    state.services.stop_and_wait(id, std::time::Duration::from_secs(5)).await;
    start_saved(app, &state, id).await
}

#[tauri::command]
pub fn local_service_runtimes(state: State<'_, AppState>) -> std::collections::HashMap<Uuid, ServiceRuntime> {
    state.services.runtimes()
}

#[tauri::command]
pub fn local_service_activity(state: State<'_, AppState>, id: Uuid) -> Vec<EntrySummary> {
    state.services.activity(id)
}

#[tauri::command]
pub fn local_service_entry(state: State<'_, AppState>, id: Uuid, seq: u64) -> Option<Entry> {
    state.services.entry(id, seq)
}

#[tauri::command]
pub fn local_service_clear(state: State<'_, AppState>, id: Uuid) {
    state.services.clear_activity(id);
}
