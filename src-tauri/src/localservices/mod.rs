//! Local services: small servers that run inside SSHVault for as long as the app is open. A saved definition is not
//! a running listener: nothing starts by itself, every service stops when the app locks or exits, and a service
//! listens on this computer's loopback address only. To reach one from another machine, forward it with an SSH
//! remote tunnel (which uses the SSH login for protection). Tauri-agnostic.

pub mod files;
pub mod serve;
pub mod webhook;

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio::sync::Notify;
use uuid::Uuid;

const MAX_RUNNING: usize = 16;
const MAX_ENTRIES: usize = 500;
const DEFAULT_HISTORY: u32 = 100;
const MAX_RESPONSE_BODY: usize = 4096;

/// Listen on `addr`. A program this app starts at the moment a service stops holds a copy of its port until it is
/// running, so a port "in use" is tried again for a quarter of a second before it is believed.
async fn bind(addr: SocketAddr) -> std::io::Result<TcpListener> {
    for _ in 0..5 {
        match TcpListener::bind(addr).await {
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => tokio::time::sleep(Duration::from_millis(50)).await,
            done => return done,
        }
    }
    TcpListener::bind(addr).await
}

fn default_true() -> bool {
    true
}
fn default_bind() -> String {
    "127.0.0.1".into()
}
fn default_path() -> String {
    "/webhook".into()
}
fn default_status() -> u16 {
    200
}
fn default_body() -> String {
    "{\"received\": true}".into()
}
fn default_max_kb() -> u32 {
    64
}
fn default_history() -> u32 {
    DEFAULT_HISTORY
}

/// What a service does, and its own settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServiceKind {
    /// Read-only downloads from one folder.
    HttpFileServer {
        directory: String,
        /// Show a page listing the folder's files.
        #[serde(default = "default_true")]
        listing: bool,
        /// Serve (and list) files and folders whose names start with a dot.
        #[serde(default)]
        allow_hidden: bool,
    },
    /// Records the requests it receives, to inspect them.
    WebhookReceiver {
        #[serde(default = "default_path")]
        path: String,
        /// Keep a preview of each request body. Off, only the size is kept.
        #[serde(default)]
        capture_body: bool,
        #[serde(default = "default_max_kb")]
        max_body_kb: u32,
        #[serde(default = "default_status")]
        response_status: u16,
        #[serde(default = "default_body")]
        response_body: String,
        #[serde(default = "default_history")]
        history: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalServiceDef {
    pub name: String,
    #[serde(flatten)]
    pub kind: ServiceKind,
    #[serde(default = "default_bind")]
    pub bind_address: String,
    /// 0 picks a free port each time the service starts.
    #[serde(default)]
    pub port: u16,
    /// Stop by itself after this many minutes.
    #[serde(default)]
    pub expire_minutes: Option<u32>,
}

pub fn loopback_ip(addr: &str) -> Option<IpAddr> {
    let a = addr.trim().trim_matches(['[', ']']);
    if a.eq_ignore_ascii_case("localhost") {
        return Some(IpAddr::from([127, 0, 0, 1]));
    }
    a.parse::<IpAddr>().ok().filter(IpAddr::is_loopback)
}

/// Why a definition can't be saved or started, in words for the person who wrote it.
pub fn validate(def: &LocalServiceDef) -> Result<(), String> {
    let name = def.name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err("Give the service a name of up to 80 characters.".into());
    }
    if loopback_ip(&def.bind_address).is_none() {
        return Err("A service can only listen on this computer (127.0.0.1, ::1 or localhost). To share it with another computer, forward it with an SSH remote tunnel; that adds the SSH login as protection.".into());
    }
    if def.expire_minutes.is_some_and(|m| m == 0 || m > 24 * 60) {
        return Err("The expiry must be between 1 minute and 24 hours.".into());
    }
    match &def.kind {
        ServiceKind::HttpFileServer { directory, .. } => {
            let d = directory.trim();
            if d.is_empty() || d.contains('\0') {
                return Err("Choose the folder to share.".into());
            }
            if !std::path::Path::new(d).is_absolute() {
                return Err("The folder must be a full path.".into());
            }
        }
        ServiceKind::WebhookReceiver { path, max_body_kb, response_status, response_body, history, .. } => {
            let ok = path.starts_with('/') && path.len() <= 200 && !path.contains(['?', '#', '\\']) && !path.chars().any(|c| c.is_whitespace() || c.is_control()) && !path.split('/').any(|s| s == "..");
            if !ok {
                return Err("The endpoint must start with / and have no spaces, ?, # or ..".into());
            }
            if !(1..=1024).contains(max_body_kb) {
                return Err("The body limit must be between 1 and 1024 KB.".into());
            }
            if !(200..=599).contains(response_status) || *response_status == 204 && !response_body.is_empty() {
                return Err("The response status must be between 200 and 599.".into());
            }
            if response_body.len() > MAX_RESPONSE_BODY {
                return Err("The response body is limited to 4096 bytes.".into());
            }
            if !(10..=MAX_ENTRIES as u32).contains(history) {
                return Err("Keep between 10 and 500 requests.".into());
            }
        }
    }
    Ok(())
}

// -- runtime state ----------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ServiceStatus {
    Stopped,
    Starting,
    Running,
    Stopping,
    Failed { message: String },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ServiceRuntime {
    pub status: ServiceStatus,
    /// `127.0.0.1:8080`, once listening.
    pub address: Option<String>,
    pub url: Option<String>,
    pub started_ms: Option<u64>,
    pub expires_ms: Option<u64>,
    pub requests: u64,
    pub bytes: u64,
    /// Why it stopped, when it did by itself (expired).
    pub note: Option<String>,
}

impl ServiceRuntime {
    fn idle(status: ServiceStatus) -> Self {
        Self { status, address: None, url: None, started_ms: None, expires_ms: None, requests: 0, bytes: 0, note: None }
    }
}

/// One request a service answered.
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub seq: u64,
    pub at_ms: u64,
    pub method: String,
    pub path: String,
    pub query: String,
    pub status: u16,
    /// Bytes of the request body (webhook) or of the answer (files).
    pub size: u64,
    pub duration_ms: u64,
    pub content_type: Option<String>,
    /// Headers with credential values hidden. Only the webhook receiver keeps them.
    pub headers: Vec<(String, String)>,
    pub body_preview: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntrySummary {
    pub seq: u64,
    pub at_ms: u64,
    pub method: String,
    pub path: String,
    pub status: u16,
    pub size: u64,
    pub duration_ms: u64,
    pub note: Option<String>,
}

impl Entry {
    fn summary(&self) -> EntrySummary {
        EntrySummary { seq: self.seq, at_ms: self.at_ms, method: self.method.clone(), path: self.path.clone(), status: self.status, size: self.size, duration_ms: self.duration_ms, note: self.note.clone() }
    }
}

/// What a running service and its handlers share.
pub struct Shared {
    pub requests: AtomicU64,
    pub bytes: AtomicU64,
    next_seq: AtomicU64,
    cap: usize,
    entries: Mutex<VecDeque<Entry>>,
    /// Token bucket for the webhook receiver: tokens left and when it was last topped up.
    bucket: Mutex<(f64, std::time::Instant)>,
}

impl Shared {
    pub fn new(cap: usize) -> Arc<Self> {
        Arc::new(Self {
            requests: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            next_seq: AtomicU64::new(1),
            cap: cap.clamp(10, MAX_ENTRIES),
            entries: Mutex::new(VecDeque::new()),
            bucket: Mutex::new((RATE_BURST, std::time::Instant::now())),
        })
    }

    /// Keep an entry (the oldest goes when full) and count it.
    pub fn record(&self, mut e: Entry) {
        e.seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        self.requests.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(e.size, Ordering::Relaxed);
        let mut list = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        if list.len() >= self.cap {
            list.pop_front();
        }
        list.push_back(e);
    }

    pub fn clear(&self) {
        self.entries.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }

    /// Whether another request may be handled now: at most [`RATE_PER_SEC`] a second, in bursts of [`RATE_BURST`].
    pub fn allow(&self) -> bool {
        let mut b = self.bucket.lock().unwrap_or_else(|p| p.into_inner());
        let now = std::time::Instant::now();
        let gained = now.duration_since(b.1).as_secs_f64() * RATE_PER_SEC;
        *b = ((b.0 + gained).min(RATE_BURST), now);
        if b.0 >= 1.0 {
            b.0 -= 1.0;
            true
        } else {
            false
        }
    }
}

pub const RATE_PER_SEC: f64 = 20.0;
pub const RATE_BURST: f64 = 40.0;

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("{0}")]
    Invalid(String),
    #[error("This service is already running.")]
    AlreadyRunning,
    #[error("Too many services are running; stop one first.")]
    TooMany,
    #[error("{0}")]
    Start(String),
}

/// Tells the window about a service's state.
pub trait ServiceSink: Send + Sync {
    fn status(&self, id: Uuid, runtime: &ServiceRuntime);
}

struct Running {
    stop: Arc<Notify>,
    generation: u64,
    task: Option<tokio::task::JoinHandle<()>>,
}

#[derive(Default)]
pub struct ServiceManager {
    running: Mutex<HashMap<Uuid, Running>>,
    last: Mutex<HashMap<Uuid, ServiceRuntime>>,
    shared: Mutex<HashMap<Uuid, Arc<Shared>>>,
    next_generation: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl ServiceManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// What every service that has run this session is doing, with fresh counters.
    pub fn runtimes(&self) -> HashMap<Uuid, ServiceRuntime> {
        let ids: Vec<Uuid> = lock(&self.last).keys().copied().collect();
        ids.into_iter().filter_map(|id| self.runtime(id).map(|r| (id, r))).collect()
    }

    pub fn runtime(&self, id: Uuid) -> Option<ServiceRuntime> {
        let mut rt = lock(&self.last).get(&id).cloned()?;
        if let Some(s) = lock(&self.shared).get(&id) {
            rt.requests = s.requests.load(Ordering::Relaxed);
            rt.bytes = s.bytes.load(Ordering::Relaxed);
        }
        Some(rt)
    }

    /// The most recent requests, newest last.
    pub fn activity(&self, id: Uuid) -> Vec<EntrySummary> {
        lock(&self.shared).get(&id).map(|s| lock(&s.entries).iter().map(Entry::summary).collect()).unwrap_or_default()
    }

    pub fn entry(&self, id: Uuid, seq: u64) -> Option<Entry> {
        lock(&self.shared).get(&id).and_then(|s| lock(&s.entries).iter().find(|e| e.seq == seq).cloned())
    }

    pub fn clear_activity(&self, id: Uuid) {
        if let Some(s) = lock(&self.shared).get(&id) {
            s.clear();
        }
    }

    pub fn is_running(&self, id: Uuid) -> bool {
        lock(&self.running).contains_key(&id)
    }

    /// Drop everything kept about a service that no longer exists.
    pub fn forget(&self, id: Uuid) {
        lock(&self.last).remove(&id);
        lock(&self.shared).remove(&id);
    }

    fn set(&self, sink: &dyn ServiceSink, id: Uuid, rt: ServiceRuntime) {
        lock(&self.last).insert(id, rt);
        if let Some(fresh) = self.runtime(id) {
            sink.status(id, &fresh);
        }
    }

    /// Start a service. The listener is open when this returns `Ok`; a failure is also reported as the service's
    /// status. Must be called inside the app's runtime.
    pub async fn start(self: &Arc<Self>, id: Uuid, def: LocalServiceDef, sink: Arc<dyn ServiceSink>) -> Result<(), ServiceError> {
        validate(&def).map_err(ServiceError::Invalid)?;
        let stop = Arc::new(Notify::new());
        let generation = self.next_generation.fetch_add(1, Ordering::Relaxed);
        {
            let mut running = lock(&self.running);
            if running.contains_key(&id) {
                return Err(ServiceError::AlreadyRunning);
            }
            if running.len() >= MAX_RUNNING {
                return Err(ServiceError::TooMany);
            }
            running.insert(id, Running { stop: stop.clone(), generation, task: None });
        }
        self.set(sink.as_ref(), id, ServiceRuntime::idle(ServiceStatus::Starting));
        let fail = |me: &Self, why: String| {
            let mut running = lock(&me.running);
            if running.get(&id).is_some_and(|r| r.generation == generation) {
                running.remove(&id);
            }
            drop(running);
            me.set(sink.as_ref(), id, ServiceRuntime::idle(ServiceStatus::Failed { message: why.clone() }));
            ServiceError::Start(why)
        };

        let history = match &def.kind {
            ServiceKind::WebhookReceiver { history, .. } => *history as usize,
            ServiceKind::HttpFileServer { .. } => 200,
        };
        let shared = Shared::new(history);
        let ip = loopback_ip(&def.bind_address).ok_or_else(|| fail(self, "That address isn't this computer's.".into()))?;
        let listener = match bind(SocketAddr::new(ip, def.port)).await {
            Ok(l) => l,
            Err(e) => return Err(fail(self, bind_text(&e, ip, def.port))),
        };
        let addr = listener.local_addr().map_err(|e| fail(self, e.to_string()))?;
        let expires = def.expire_minutes.map(|m| tokio::time::Instant::now() + Duration::from_secs(u64::from(m) * 60));
        let (started_ms, expires_ms) = (now_ms(), def.expire_minutes.map(|m| now_ms() + u64::from(m) * 60_000));

        let me = Arc::clone(self);
        let fut: std::pin::Pin<Box<dyn std::future::Future<Output = serve::End> + Send>> = match def.kind.clone() {
            ServiceKind::HttpFileServer { directory, listing, allow_hidden } => {
                let root = match files::prepare(&directory).await {
                    Ok(r) => r,
                    Err(why) => return Err(fail(self, why)),
                };
                Box::pin(files::run(listener, stop.clone(), expires, root, listing, allow_hidden, shared.clone()))
            }
            ServiceKind::WebhookReceiver { path, capture_body, max_body_kb, response_status, response_body, .. } => {
                let cfg = webhook::Config { path, capture_body, max_body: max_body_kb as usize * 1024, response_status, response_body };
                Box::pin(webhook::run(listener, stop.clone(), expires, cfg, shared.clone()))
            }
        };
        lock(&self.shared).insert(id, shared);
        let address = addr.to_string();
        let url = Some(format!("http://{address}"));
        let running_rt = ServiceRuntime { status: ServiceStatus::Running, address: Some(address.clone()), url: url.clone(), started_ms: Some(started_ms), expires_ms, requests: 0, bytes: 0, note: None };
        self.set(sink.as_ref(), id, running_rt.clone());

        // spawn-ok: only called from async service commands
        let task = tokio::spawn(async move {
            let end = fut.await;
            let mut running = lock(&me.running);
            match running.get(&id).map(|r| r.generation) {
                // A newer start of this service owns the entry and the status now.
                Some(g) if g != generation => return,
                Some(_) => {
                    running.remove(&id);
                }
                None => {}
            }
            drop(running);
            let note = (end == serve::End::Expired).then(|| "Stopped: its time ran out.".to_string());
            me.set(sink.as_ref(), id, ServiceRuntime { status: ServiceStatus::Stopped, address: None, url: None, note, ..running_rt });
        });
        if let Some(r) = lock(&self.running).get_mut(&id) {
            if r.generation == generation {
                r.task = Some(task);
            }
        }
        Ok(())
    }

    /// Stop a service and wait (up to `wait`) until its port is really closed, so a start that follows can reuse it.
    pub async fn stop_and_wait(&self, id: Uuid, wait: Duration) {
        let entry = lock(&self.running).remove(&id);
        if let Some(mut r) = entry {
            r.stop.notify_one();
            if let Some(task) = r.task.take() {
                let _ = tokio::time::timeout(wait, task).await;
            }
            if let Some(rt) = lock(&self.last).get_mut(&id) {
                rt.status = ServiceStatus::Stopped;
                (rt.address, rt.url, rt.expires_ms) = (None, None, None);
            }
        }
    }

    /// Stop everything without waiting (the app is locking or closing). Tasks end as they see the signal.
    pub fn stop_all(&self) {
        let all: Vec<(Uuid, Running)> = lock(&self.running).drain().collect();
        for (id, r) in all {
            r.stop.notify_one();
            if let Some(rt) = lock(&self.last).get_mut(&id) {
                rt.status = ServiceStatus::Stopped;
                (rt.address, rt.url, rt.expires_ms) = (None, None, None);
            }
        }
    }
}

fn bind_text(e: &std::io::Error, ip: IpAddr, port: u16) -> String {
    match e.kind() {
        std::io::ErrorKind::AddrInUse => format!("Port {port} is already used by another program. Choose another port, or 0 for a free one."),
        std::io::ErrorKind::PermissionDenied => format!("This account may not listen on port {port}. Choose a port above 1024."),
        std::io::ErrorKind::AddrNotAvailable => format!("{ip} is not available on this computer."),
        _ => format!("Could not listen on {ip}:{port}: {e}"),
    }
}

#[cfg(test)]
mod tests;
