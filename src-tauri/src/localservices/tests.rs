use super::*;
use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Quiet;
impl ServiceSink for Quiet {
    fn status(&self, _: Uuid, _: &ServiceRuntime) {}
}

/// Collects the states a service reports.
#[derive(Default)]
struct Recorder(Mutex<Vec<String>>);
impl ServiceSink for Recorder {
    fn status(&self, _: Uuid, rt: &ServiceRuntime) {
        let s = match &rt.status {
            ServiceStatus::Stopped => "stopped".to_string(),
            ServiceStatus::Starting => "starting".into(),
            ServiceStatus::Running => "running".into(),
            ServiceStatus::Stopping => "stopping".into(),
            ServiceStatus::Failed { .. } => "failed".into(),
        };
        self.0.lock().unwrap().push(s);
    }
}

fn files_def(dir: &Path) -> LocalServiceDef {
    LocalServiceDef { name: "share".into(), kind: ServiceKind::HttpFileServer { directory: dir.to_string_lossy().into_owned(), listing: true, allow_hidden: false }, bind_address: "127.0.0.1".into(), port: 0, expire_minutes: None }
}

fn hook_def() -> LocalServiceDef {
    LocalServiceDef {
        name: "hooks".into(),
        kind: ServiceKind::WebhookReceiver { path: "/webhook".into(), capture_body: true, max_body_kb: 1, response_status: 200, response_body: "{\"received\": true}".into(), history: 10 },
        bind_address: "127.0.0.1".into(),
        port: 0,
        expire_minutes: None,
    }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sshvault-ls-{name}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}

use std::path::PathBuf;

/// One raw HTTP exchange. Returns the whole answer as text (lossy).
async fn raw(addr: &str, request: &str) -> String {
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(request.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut out)).await;
    String::from_utf8_lossy(&out).into_owned()
}

fn get(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
}

fn status_of(answer: &str) -> u16 {
    answer.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0)
}

async fn start(mgr: &Arc<ServiceManager>, def: LocalServiceDef) -> (Uuid, String) {
    let id = Uuid::new_v4();
    mgr.start(id, def, Arc::new(Quiet)).await.unwrap();
    let addr = mgr.runtime(id).unwrap().address.unwrap();
    (id, addr)
}

// -- validation --------------------------------------------------------------------

#[test]
fn only_loopback_addresses_are_accepted() {
    let dir = std::env::temp_dir();
    assert!(validate(&files_def(&dir)).is_ok());
    for ok in ["127.0.0.1", "localhost", "::1", "[::1]", "127.0.0.9"] {
        assert!(validate(&LocalServiceDef { bind_address: ok.into(), ..files_def(&dir) }).is_ok(), "{ok}");
    }
    for bad in ["0.0.0.0", "::", "192.168.1.5", "example.com", "", "*"] {
        let err = validate(&LocalServiceDef { bind_address: bad.into(), ..files_def(&dir) }).unwrap_err();
        assert!(err.contains("SSH remote tunnel"), "{bad}: {err}");
    }
}

#[test]
fn definitions_are_checked_field_by_field() {
    let dir = std::env::temp_dir();
    assert!(validate(&LocalServiceDef { name: "  ".into(), ..files_def(&dir) }).is_err());
    assert!(validate(&LocalServiceDef { expire_minutes: Some(0), ..files_def(&dir) }).is_err());
    assert!(validate(&LocalServiceDef { expire_minutes: Some(24 * 60 + 1), ..files_def(&dir) }).is_err());
    assert!(validate(&files_def(Path::new("relative/dir"))).is_err());
    let mut h = hook_def();
    assert!(validate(&h).is_ok());
    for bad in ["webhook", "/a b", "/a?x=1", "/a/../b", "/a#f", "/a\\b"] {
        if let ServiceKind::WebhookReceiver { path, .. } = &mut h.kind {
            *path = bad.into();
        }
        assert!(validate(&h).is_err(), "{bad}");
    }
}

#[test]
fn an_old_definition_with_missing_fields_still_loads() {
    let d: LocalServiceDef = serde_json::from_str(r#"{"name":"x","type":"webhook_receiver"}"#).unwrap();
    assert_eq!(d.bind_address, "127.0.0.1");
    assert!(matches!(d.kind, ServiceKind::WebhookReceiver { ref path, capture_body: false, .. } if path == "/webhook"));
}

// -- lifecycle -----------------------------------------------------------------------

#[tokio::test]
async fn a_started_service_listens_and_a_stopped_one_does_not() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("life");
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    assert!(mgr.is_running(id));
    assert_eq!(mgr.runtime(id).unwrap().status, ServiceStatus::Running);
    assert_eq!(status_of(&raw(&addr, &get("/")).await), 200);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
    assert!(!mgr.is_running(id));
    assert_eq!(mgr.runtime(id).unwrap().status, ServiceStatus::Stopped);
    assert!(tokio::net::TcpStream::connect(&addr).await.is_err(), "the port is closed after Stop");
}

#[tokio::test]
async fn start_stop_can_be_repeated_on_the_same_port() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("repeat");
    let id = Uuid::new_v4();
    mgr.start(id, files_def(&dir), Arc::new(Quiet)).await.unwrap();
    let port: u16 = mgr.runtime(id).unwrap().address.unwrap().rsplit(':').next().unwrap().parse().unwrap();
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
    for _ in 0..15 {
        mgr.start(id, LocalServiceDef { port, ..files_def(&dir) }, Arc::new(Quiet)).await.unwrap();
        assert_eq!(status_of(&raw(&format!("127.0.0.1:{port}"), &get("/")).await), 200);
        mgr.stop_and_wait(id, Duration::from_secs(5)).await;
    }
}

#[tokio::test]
async fn a_port_that_is_freed_a_moment_later_can_still_be_used() {
    let held = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = held.local_addr().unwrap().port();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(80)).await;
        drop(held);
    });
    let (mgr, id, dir) = (Arc::new(ServiceManager::new()), Uuid::new_v4(), tmp("freed"));
    mgr.start(id, LocalServiceDef { port, ..files_def(&dir) }, Arc::new(Quiet)).await.unwrap();
    assert!(mgr.is_running(id));
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn a_second_start_and_a_port_conflict_are_refused_with_a_reason() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("conflict");
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    assert!(matches!(mgr.start(id, files_def(&dir), Arc::new(Quiet)).await, Err(ServiceError::AlreadyRunning)));
    let port: u16 = addr.rsplit(':').next().unwrap().parse().unwrap();
    let other = Uuid::new_v4();
    let rec = Arc::new(Recorder::default());
    let err = mgr.start(other, LocalServiceDef { port, ..hook_def() }, rec.clone()).await.unwrap_err();
    assert!(err.to_string().contains("already used"), "{err}");
    assert!(matches!(mgr.runtime(other).unwrap().status, ServiceStatus::Failed { .. }), "never a false Running");
    assert!(!mgr.is_running(other));
    assert_eq!(*rec.0.lock().unwrap(), ["starting", "failed"]);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn a_missing_folder_fails_the_start_and_leaves_no_listener() {
    let mgr = Arc::new(ServiceManager::new());
    let id = Uuid::new_v4();
    let err = mgr.start(id, files_def(&std::env::temp_dir().join(format!("nope-{id}"))), Arc::new(Quiet)).await.unwrap_err();
    assert!(err.to_string().contains("does not exist"), "{err}");
    assert!(!mgr.is_running(id));
    assert!(matches!(mgr.runtime(id).unwrap().status, ServiceStatus::Failed { .. }));
}

#[tokio::test]
async fn a_service_stops_by_itself_when_its_time_runs_out() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("expire");
    let id = Uuid::new_v4();
    // Short expiry through the runtime's own clock: pause time so one minute passes at once.
    tokio::time::pause();
    mgr.start(id, LocalServiceDef { expire_minutes: Some(1), ..files_def(&dir) }, Arc::new(Quiet)).await.unwrap();
    let addr = mgr.runtime(id).unwrap().address.unwrap();
    assert!(mgr.runtime(id).unwrap().expires_ms.is_some());
    tokio::time::advance(Duration::from_secs(61)).await;
    for _ in 0..50 {
        tokio::task::yield_now().await;
        if !mgr.is_running(id) {
            break;
        }
    }
    assert!(!mgr.is_running(id), "expired");
    let rt = mgr.runtime(id).unwrap();
    assert_eq!(rt.status, ServiceStatus::Stopped);
    assert!(rt.note.unwrap().contains("time ran out"));
    tokio::time::resume();
    assert!(tokio::net::TcpStream::connect(&addr).await.is_err());
}

#[tokio::test]
async fn stop_all_closes_every_listener() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("all");
    let (a, addr_a) = start(&mgr, files_def(&dir)).await;
    let (b, addr_b) = start(&mgr, hook_def()).await;
    mgr.stop_all();
    for _ in 0..100 {
        if tokio::net::TcpStream::connect(&addr_a).await.is_err() && tokio::net::TcpStream::connect(&addr_b).await.is_err() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(tokio::net::TcpStream::connect(&addr_a).await.is_err() && tokio::net::TcpStream::connect(&addr_b).await.is_err());
    assert!(!mgr.is_running(a) && !mgr.is_running(b));
}

#[tokio::test]
async fn stopping_cuts_off_a_client_that_holds_a_connection_open() {
    let mgr = Arc::new(ServiceManager::new());
    let (id, addr) = start(&mgr, hook_def()).await;
    let mut idle = tokio::net::TcpStream::connect(&addr).await.unwrap();
    idle.write_all(b"POST /webhook HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 10\r\n\r\nab").await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let t = std::time::Instant::now();
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
    assert!(t.elapsed() < Duration::from_secs(3), "stop must not wait for a slow client");
    let mut buf = [0u8; 16];
    assert_eq!(idle.read(&mut buf).await.unwrap_or(0), 0, "the held connection was closed");
}

// -- file server -------------------------------------------------------------------

#[tokio::test]
async fn files_download_with_the_right_content_and_type_and_head_has_no_body() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("dl");
    std::fs::write(dir.join("a.json"), "{\"x\":1}").unwrap();
    std::fs::create_dir(dir.join("sub")).unwrap();
    std::fs::write(dir.join("sub").join("n.txt"), "hello").unwrap();
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    let a = raw(&addr, &get("/a.json")).await;
    assert_eq!(status_of(&a), 200);
    assert!(a.contains("content-type: application/json") && a.ends_with("{\"x\":1}"), "{a}");
    assert!(a.to_lowercase().contains("content-security-policy: sandbox") && a.to_lowercase().contains("nosniff"));
    assert!(raw(&addr, &get("/sub/n.txt")).await.ends_with("hello"));
    let h = raw(&addr, "HEAD /sub/n.txt HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").await;
    assert!(h.contains("content-length: 5") && !h.contains("hello"), "{h}");
    assert_eq!(status_of(&raw(&addr, &get("/missing")).await), 404);
    assert_eq!(status_of(&raw(&addr, &get("/sub")).await), 301);
    assert!(raw(&addr, &get("/")).await.contains("a.json"));
    assert!(mgr.runtime(id).unwrap().requests >= 6);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn the_file_server_is_read_only() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("ro");
    std::fs::write(dir.join("a.txt"), "keep").unwrap();
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    for m in ["PUT", "POST", "DELETE", "PATCH", "OPTIONS", "MOVE"] {
        let a = raw(&addr, &format!("{m} /a.txt HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 3\r\nConnection: close\r\n\r\nnew")).await;
        assert_eq!(status_of(&a), 405, "{m}");
    }
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "keep");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn traversal_in_every_spelling_is_refused() {
    let mgr = Arc::new(ServiceManager::new());
    let outer = tmp("trav");
    std::fs::write(outer.join("secret.txt"), "TOPSECRET").unwrap();
    let dir = outer.join("share");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("ok.txt"), "fine").unwrap();
    // A sibling whose name starts with the shared folder's name: a text-prefix check would let it through.
    let sibling = outer.join("share-evil");
    std::fs::create_dir(&sibling).unwrap();
    std::fs::write(sibling.join("x.txt"), "TOPSECRET").unwrap();
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    for p in ["/../secret.txt", "/%2e%2e/secret.txt", "/%2E%2E/secret.txt", "/..%2fsecret.txt", "/%2e%2e%2fsecret.txt", "/a/../../secret.txt", "/..%5csecret.txt", "/../share-evil/x.txt", "//../secret.txt", "/%00", "/ok.txt%00.png", "/.%2e/secret.txt", "/%c0%ae%c0%ae/secret.txt"] {
        let a = raw(&addr, &get(p)).await;
        assert!(!a.contains("TOPSECRET"), "{p} leaked: {a}");
        assert_ne!(status_of(&a), 200, "{p}");
    }
    assert!(raw(&addr, &get("/ok.txt")).await.ends_with("fine"));
    // The refusals are in the activity list with a reason.
    assert!(mgr.activity(id).iter().any(|e| e.note.as_deref().is_some_and(|n| n.contains("blocked"))));
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_that_leaves_the_folder_is_not_followed_or_listed() {
    let mgr = Arc::new(ServiceManager::new());
    let outer = tmp("link");
    std::fs::write(outer.join("secret.txt"), "TOPSECRET").unwrap();
    std::fs::create_dir(outer.join("private")).unwrap();
    std::fs::write(outer.join("private").join("p.txt"), "TOPSECRET").unwrap();
    let dir = outer.join("share");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("ok.txt"), "fine").unwrap();
    std::os::unix::fs::symlink(outer.join("secret.txt"), dir.join("file-link")).unwrap();
    std::os::unix::fs::symlink(outer.join("private"), dir.join("dir-link")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", dir.join("passwd")).unwrap();
    std::os::unix::fs::symlink(dir.join("ok.txt"), dir.join("inside-link")).unwrap();
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    for p in ["/file-link", "/dir-link/p.txt", "/passwd", "/dir-link/"] {
        let a = raw(&addr, &get(p)).await;
        assert!(!a.contains("TOPSECRET") && !a.contains("root:"), "{p}: {a}");
        assert_eq!(status_of(&a), 404, "{p}");
    }
    let listing = raw(&addr, &get("/")).await;
    assert!(listing.contains("ok.txt") && listing.contains("inside-link"));
    assert!(!listing.contains("file-link") && !listing.contains("dir-link") && !listing.contains("passwd"), "{listing}");
    // A link that stays inside is fine.
    assert!(raw(&addr, &get("/inside-link")).await.ends_with("fine"));
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[cfg(unix)]
#[tokio::test]
async fn special_files_are_not_served() {
    let dir = tmp("special");
    let fifo = dir.join("pipe");
    let c = std::ffi::CString::new(fifo.to_string_lossy().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    let root = dir.clone();
    let real = super::files::resolve(&root, "/pipe", false).await.unwrap();
    assert!(matches!(super::files::open_checked(&root, &real).await, Err(super::files::Deny::Blocked(_))));
}

#[tokio::test]
async fn hidden_files_are_not_served_or_listed_unless_allowed() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("hidden");
    std::fs::write(dir.join(".env"), "TOPSECRET").unwrap();
    std::fs::write(dir.join("a.txt"), "x").unwrap();
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    assert_eq!(status_of(&raw(&addr, &get("/.env")).await), 404);
    assert!(!raw(&addr, &get("/")).await.contains(".env"));
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
    let mut def = files_def(&dir);
    if let ServiceKind::HttpFileServer { allow_hidden, .. } = &mut def.kind {
        *allow_hidden = true;
    }
    let (id, addr) = start(&mgr, def).await;
    assert_eq!(status_of(&raw(&addr, &get("/.env")).await), 200);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn names_in_the_listing_cannot_inject_markup() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("xss");
    // Windows allows neither `<` nor `>` in a file name, but these need escaping too.
    std::fs::write(dir.join("a&b's.txt"), "x").unwrap();
    #[cfg(unix)]
    std::fs::write(dir.join("<img src=x onerror=alert(1)>.txt"), "x").unwrap();
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    let l = raw(&addr, &get("/")).await;
    assert!(!l.contains("a&b's") && l.contains("a&amp;b&#39;s"), "{l}");
    #[cfg(unix)]
    assert!(!l.contains("<img src=x") && l.contains("&lt;img src=x"), "{l}");
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn a_request_that_names_another_host_is_refused() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("rebind");
    std::fs::write(dir.join("a.txt"), "x").unwrap();
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    let a = raw(&addr, "GET /a.txt HTTP/1.1\r\nHost: attacker.example\r\nConnection: close\r\n\r\n").await;
    assert_eq!(status_of(&a), 421);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn a_large_file_streams_in_full() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("big");
    let data: Vec<u8> = (0..(5 * 1024 * 1024)).map(|i| (i % 251) as u8).collect();
    std::fs::write(dir.join("big.bin"), &data).unwrap();
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    let mut s = tokio::net::TcpStream::connect(&addr).await.unwrap();
    s.write_all(get("/big.bin").as_bytes()).await.unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).await.unwrap();
    let at = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    assert_eq!(&out[at..], &data[..]);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn many_downloads_at_once_all_complete() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("par");
    std::fs::write(dir.join("a.txt"), "x".repeat(100_000)).unwrap();
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    let tasks: Vec<_> = (0..40).map(|_| { let a = addr.clone(); tokio::spawn(async move { raw(&a, &get("/a.txt")).await }) }).collect();
    for t in tasks {
        let a = t.await.unwrap();
        assert_eq!(status_of(&a), 200);
        assert!(a.ends_with(&"x".repeat(100_000)));
    }
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

// -- path helper (no server) ----------------------------------------------------------

#[test]
fn clean_parts_keeps_names_and_drops_nothing_else() {
    use super::files::{clean_parts, Deny};
    assert_eq!(clean_parts("/a/b.txt", false).unwrap(), ["a", "b.txt"]);
    assert_eq!(clean_parts("/a//./b/", false).unwrap(), ["a", "b"]);
    assert_eq!(clean_parts("/", false).unwrap(), Vec::<String>::new());
    assert_eq!(clean_parts("/a%20b", false).unwrap(), ["a b"]);
    assert!(matches!(clean_parts("/..", false), Err(Deny::Blocked(_))));
    assert!(matches!(clean_parts("/a/%2e%2E/b", false), Err(Deny::Blocked(_))));
    assert!(matches!(clean_parts("/a%5Cb", false), Err(Deny::Blocked(_))));
    assert!(matches!(clean_parts("/%ff", false), Err(Deny::Blocked(_))));
    assert!(matches!(clean_parts("/.git/config", false), Err(Deny::Blocked(_))));
    assert!(clean_parts("/.git/config", true).is_ok());
    assert!(matches!(clean_parts("nolead", false), Err(Deny::NotFound)));
}

// -- webhook receiver ---------------------------------------------------------------

fn post(path: &str, headers: &str, body: &str) -> String {
    format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}", body.len())
}

#[tokio::test]
async fn a_webhook_is_answered_recorded_and_its_secrets_are_hidden() {
    let mgr = Arc::new(ServiceManager::new());
    let (id, addr) = start(&mgr, hook_def()).await;
    let body = "{\"event\":\"deploy\",\"password\":\"hunter2\",\"status\":\"success\"}";
    let a = raw(&addr, &post("/webhook?token=QSECRET&x=1", "Content-Type: application/json\r\nAuthorization: Bearer ASECRET\r\nCookie: sid=CSECRET\r\nX-GitLab-Token: GSECRET\r\nX-Event: push\r\n", body)).await;
    assert_eq!(status_of(&a), 200);
    assert!(a.ends_with("{\"received\": true}"));
    let list = mgr.activity(id);
    assert_eq!(list.len(), 1);
    let e = mgr.entry(id, list[0].seq).unwrap();
    assert_eq!((e.method.as_str(), e.path.as_str(), e.status), ("POST", "/webhook", 200));
    assert_eq!(e.size, body.len() as u64);
    assert_eq!(e.content_type.as_deref(), Some("application/json"));
    let everything = format!("{e:?}");
    for s in ["ASECRET", "CSECRET", "GSECRET", "QSECRET", "hunter2"] {
        assert!(!everything.contains(s), "{s} was kept: {everything}");
    }
    assert!(everything.contains("push") && everything.contains("deploy") && everything.contains("x=1"));
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn the_body_is_not_kept_unless_capture_is_on() {
    let mgr = Arc::new(ServiceManager::new());
    let mut def = hook_def();
    if let ServiceKind::WebhookReceiver { capture_body, .. } = &mut def.kind {
        *capture_body = false;
    }
    let (id, addr) = start(&mgr, def).await;
    raw(&addr, &post("/webhook", "", "private payload")).await;
    let e = mgr.entry(id, mgr.activity(id)[0].seq).unwrap();
    assert!(e.body_preview.is_none());
    assert_eq!(e.size, 15);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn an_oversized_body_is_refused_and_the_receiver_keeps_working() {
    let mgr = Arc::new(ServiceManager::new());
    let (id, addr) = start(&mgr, hook_def()).await;
    // Declared too big: refused before reading.
    let a = raw(&addr, &post("/webhook", "", &"x".repeat(2000))).await;
    assert_eq!(status_of(&a), 413);
    // Chunked, no length: cut off at the limit.
    let chunk = "x".repeat(900);
    let chunked = format!("POST /webhook HTTP/1.1\r\nHost: 127.0.0.1\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{0:x}\r\n{1}\r\n{0:x}\r\n{1}\r\n0\r\n\r\n", chunk.len(), chunk);
    assert_eq!(status_of(&raw(&addr, &chunked).await), 413);
    let e = mgr.entry(id, mgr.activity(id)[0].seq).unwrap();
    assert!(e.body_preview.is_none() && e.note.unwrap().contains("limit"));
    assert_eq!(status_of(&raw(&addr, &post("/webhook", "", "small")).await), 200);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn other_paths_are_recorded_and_health_answers() {
    let mgr = Arc::new(ServiceManager::new());
    let (id, addr) = start(&mgr, hook_def()).await;
    assert_eq!(status_of(&raw(&addr, &get("/health")).await), 200);
    assert_eq!(status_of(&raw(&addr, &get("/wrong")).await), 404);
    let list = mgr.activity(id);
    assert_eq!(list.iter().map(|e| (e.path.as_str(), e.status)).collect::<Vec<_>>(), [("/health", 200), ("/wrong", 404)]);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn history_is_bounded_and_can_be_cleared() {
    let mgr = Arc::new(ServiceManager::new());
    let (id, addr) = start(&mgr, hook_def()).await;
    for i in 0..25 {
        assert_eq!(status_of(&raw(&addr, &post("/webhook", "", &format!("n{i}"))).await), if i < 40 { 200 } else { 429 });
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    let list = mgr.activity(id);
    assert_eq!(list.len(), 10, "history 10 keeps the newest ten");
    assert_eq!(mgr.runtime(id).unwrap().requests, 25, "the count is not capped");
    mgr.clear_activity(id);
    assert!(mgr.activity(id).is_empty());
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn a_flood_gets_429_instead_of_being_recorded_forever() {
    let mgr = Arc::new(ServiceManager::new());
    let (id, addr) = start(&mgr, hook_def()).await;
    let mut codes = Vec::new();
    for _ in 0..120 {
        codes.push(status_of(&raw(&addr, &get("/health")).await));
    }
    assert!(codes.contains(&429), "rate limit never kicked in: {codes:?}");
    assert!(codes.iter().filter(|c| **c == 200).count() >= 40);
    assert!(mgr.activity(id).len() <= 10);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn the_response_is_the_configured_one() {
    let mgr = Arc::new(ServiceManager::new());
    let mut def = hook_def();
    if let ServiceKind::WebhookReceiver { response_status, response_body, .. } = &mut def.kind {
        *response_status = 202;
        *response_body = "queued".into();
    }
    let (id, addr) = start(&mgr, def).await;
    let a = raw(&addr, &post("/webhook", "", "x")).await;
    assert_eq!(status_of(&a), 202);
    assert!(a.contains("text/plain") && a.ends_with("queued"));
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn no_requests_are_accepted_after_stop() {
    let mgr = Arc::new(ServiceManager::new());
    let (id, addr) = start(&mgr, hook_def()).await;
    assert_eq!(status_of(&raw(&addr, &post("/webhook", "", "a")).await), 200);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
    assert!(tokio::net::TcpStream::connect(&addr).await.is_err());
}

#[tokio::test]
async fn forgetting_a_service_drops_its_history() {
    let mgr = Arc::new(ServiceManager::new());
    let (id, addr) = start(&mgr, hook_def()).await;
    raw(&addr, &post("/webhook", "", "a")).await;
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
    mgr.forget(id);
    assert!(mgr.runtime(id).is_none() && mgr.activity(id).is_empty());
}

// -- persistence ------------------------------------------------------------------------

#[test]
fn a_saved_definition_survives_a_reload_and_leaves_other_collections_alone() {
    use crate::vault::{testutil::new_vault, Base, Collection};
    let (_dir, v) = new_vault();
    let host_id = Uuid::new_v4();
    let host = crate::models::Host { label: "web".into(), hostname: "h".into(), port: 22, group: String::new(), tags: vec![], notes: String::new(), ..Default::default() };
    v.put(Collection::Hosts, host_id, &host, Base::New).unwrap();
    let id = Uuid::new_v4();
    let def = hook_def();
    v.put(Collection::LocalServices, id, &def, Base::New).unwrap();

    let back = v.get::<LocalServiceDef>(Collection::LocalServices, id).unwrap().data.unwrap();
    assert_eq!(back, def);
    assert_eq!(v.list::<LocalServiceDef>(Collection::LocalServices).unwrap().records.len(), 1);
    // The definition says what to run, not that it is running, and holds no secret to protect.
    let json = serde_json::to_string(&back).unwrap();
    assert!(!json.contains("running") && !json.contains("password"));
    // Other collections are untouched, and the new one lives in its own folder.
    assert_eq!(v.list::<crate::models::Host>(Collection::Hosts).unwrap().records.len(), 1);
    assert_eq!(Collection::LocalServices.dir_name(), "local_services");
    assert!(Collection::from_dir_name("local_services").is_some());
    assert!(v.root().join("local_services").is_dir());
}

// -- resources ------------------------------------------------------------------------

/// This process's resident memory in bytes (Linux).
#[cfg(target_os = "linux")]
fn rss_bytes() -> u64 {
    let statm = std::fs::read_to_string("/proc/self/statm").unwrap();
    statm.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() * 4096
}

/// A 1 GiB file is downloaded while memory is watched. If the server read whole files into memory the growth would be
/// about a gigabyte; streamed in 64 KiB pieces it stays small. Run on request: `--include-ignored`.
#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore]
async fn a_one_gigabyte_download_is_streamed_not_held_in_memory() {
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("gig");
    let size: u64 = 1024 * 1024 * 1024;
    std::fs::File::create(dir.join("big.bin")).unwrap().set_len(size).unwrap();
    let (id, addr) = start(&mgr, files_def(&dir)).await;
    let before = rss_bytes();
    let mut peak = before;
    let started = std::time::Instant::now();
    let mut s = tokio::net::TcpStream::connect(&addr).await.unwrap();
    s.write_all(get("/big.bin").as_bytes()).await.unwrap();
    let (mut total, mut buf) = (0u64, vec![0u8; 256 * 1024]);
    loop {
        let n = s.read(&mut buf).await.unwrap();
        if n == 0 {
            break;
        }
        total += n as u64;
        peak = peak.max(rss_bytes());
    }
    let secs = started.elapsed().as_secs_f64();
    eprintln!("downloaded {} MiB in {:.2}s ({:.0} MiB/s); memory before {} MiB, peak {} MiB, growth {} MiB", total / 1048576, secs, total as f64 / 1048576.0 / secs, before / 1048576, peak / 1048576, (peak - before) / 1048576);
    assert!(total >= size, "got {total}");
    assert!(peak - before < 64 * 1024 * 1024, "memory grew by {} MiB while streaming 1 GiB", (peak - before) / 1048576);
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
}

/// Starting and stopping many times must not leak tasks or sockets.
#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore]
async fn many_start_stop_cycles_leave_no_open_sockets_behind() {
    let fds = || std::fs::read_dir("/proc/self/fd").unwrap().count();
    let mgr = Arc::new(ServiceManager::new());
    let dir = tmp("cycles");
    let id = Uuid::new_v4();
    // Warm up once so lazily opened descriptors are counted before the baseline.
    mgr.start(id, files_def(&dir), Arc::new(Quiet)).await.unwrap();
    mgr.stop_and_wait(id, Duration::from_secs(5)).await;
    let baseline = fds();
    for _ in 0..300 {
        mgr.start(id, hook_def(), Arc::new(Quiet)).await.unwrap();
        let addr = mgr.runtime(id).unwrap().address.unwrap();
        let _ = raw(&addr, &get("/health")).await;
        mgr.stop_and_wait(id, Duration::from_secs(5)).await;
    }
    let after = fds();
    eprintln!("open descriptors: before {baseline}, after 300 cycles {after}; memory {} MiB", rss_bytes() / 1048576);
    assert!(after <= baseline + 3, "descriptors grew from {baseline} to {after}");
}
