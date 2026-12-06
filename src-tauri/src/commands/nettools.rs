//! Network toolkit commands: one-off checks of a target the person typed.

use super::*;
use crate::nettools as nt;

fn out<T>(r: Result<T, String>) -> ApiResult<T> {
    r.map_err(|m| ApiError::new("validation", m))
}

fn cancelled() -> ApiError {
    ApiError::new("cancelled", "Cancelled.")
}

#[tauri::command]
pub async fn net_tcp_check(state: State<'_, AppState>, run_id: String, host: String, port: u16, timeout_ms: u64) -> ApiResult<nt::TcpResult> {
    let runs = state.nettools.clone();
    out(runs.run(&run_id, nt::tcp_check(&host, port, nt::clamp_timeout(timeout_ms))).await.ok_or_else(cancelled)?)
}

#[tauri::command]
pub async fn net_dns_lookup(state: State<'_, AppState>, run_id: String, name: String, record_type: String, timeout_ms: u64) -> ApiResult<nt::DnsResult> {
    let runs = state.nettools.clone();
    out(runs.run(&run_id, nt::dns_lookup(&name, &record_type, nt::clamp_timeout(timeout_ms))).await.ok_or_else(cancelled)?)
}

#[tauri::command]
pub async fn net_http_inspect(state: State<'_, AppState>, run_id: String, spec: nt::HttpSpec) -> ApiResult<nt::HttpOut> {
    let runs = state.nettools.clone();
    out(runs.run(&run_id, nt::http_inspect(spec)).await.ok_or_else(cancelled)?)
}

#[tauri::command]
pub async fn net_tls_inspect(state: State<'_, AppState>, run_id: String, host: String, port: u16, timeout_ms: u64) -> ApiResult<nt::TlsOut> {
    let runs = state.nettools.clone();
    out(runs.run(&run_id, nt::tls_inspect(&host, port, nt::clamp_timeout(timeout_ms))).await.ok_or_else(cancelled)?)
}

#[tauri::command]
pub fn net_port_check(address: String, port: u16) -> nt::PortOut {
    nt::port_check(&address, port)
}

#[tauri::command]
pub fn net_cancel(state: State<'_, AppState>, run_id: String) {
    state.nettools.cancel(&run_id);
}
