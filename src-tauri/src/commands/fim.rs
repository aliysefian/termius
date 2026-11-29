//! File Integrity: keep and read back the page's saved state (policies, baselines, events). The scanning itself runs
//! over the existing watch connection (`monitor_open` / `monitor_exec`), so there is no second connection manager here.

use super::*;

fn key(state: &AppState) -> ApiResult<crate::crypto::MasterKey> {
    Ok(state.session.with_vault(|v| Ok(v.master_key().clone()))?)
}

/// The saved state as JSON, or `None` when nothing has been saved yet.
#[tauri::command]
pub async fn fim_load(state: State<'_, AppState>) -> ApiResult<Option<String>> {
    Ok(state.fim.load(&key(&state)?))
}

/// Replace the saved state. The page sends the whole document.
#[tauri::command]
pub async fn fim_save(state: State<'_, AppState>, json: String) -> ApiResult<()> {
    state.fim.save(&key(&state)?, &json).map_err(|e| ApiError::new("fim_save", e.to_string()))
}
