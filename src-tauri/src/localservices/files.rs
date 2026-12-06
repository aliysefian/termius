//! The read-only file server. It only ever answers GET and HEAD, and only for files inside the shared folder.
//!
//! A request path is decoded, split into parts and refused if any part is `..`, contains a separator or a NUL, or
//! (unless allowed) starts with a dot. What is left is joined to the folder and *resolved* by the operating system
//! (links followed); the result must still be inside the folder, compared part by part, not as text. The file is then
//! opened without following a final link and checked again against what was resolved, so a link swapped in between
//! is caught. Replacing a folder in the middle of the path needs write access to the shared folder itself, which is
//! outside what this server can defend against.

use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use bytes::Bytes;
use http_body_util::{BodyExt, StreamBody};
use hyper::body::{Frame, Incoming};
use hyper::{Method, Request, Response};
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use tokio::sync::Notify;

use super::serve::{self, full, text, Body, End, Limits};
use super::{now_ms, Entry, Shared};

const CHUNK: usize = 64 * 1024;
const MAX_LISTING: usize = 2000;
const MAX_PATH: usize = 2048;

/// Why a path was refused. The client gets the same "not found" for all of them, so it learns nothing about what
/// exists outside the folder; the reason goes in the activity list.
#[derive(Debug, PartialEq, Eq)]
pub enum Deny {
    NotFound,
    Blocked(&'static str),
}

/// The canonical shared folder, or why it can't be shared.
pub async fn prepare(directory: &str) -> Result<PathBuf, String> {
    let dir = directory.trim().to_string();
    let root = tokio::fs::canonicalize(&dir).await.map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("The folder {dir} does not exist."),
        std::io::ErrorKind::PermissionDenied => format!("The folder {dir} cannot be accessed."),
        _ => format!("The folder {dir} cannot be used: {e}"),
    })?;
    let meta = tokio::fs::metadata(&root).await.map_err(|e| e.to_string())?;
    if !meta.is_dir() {
        return Err(format!("{dir} is not a folder."));
    }
    let _listing = tokio::fs::read_dir(&root).await.map_err(|_| format!("The folder {dir} cannot be read."))?;
    Ok(root)
}

/// The parts of a URL path, or why it is refused. Pure: nothing on disk is touched.
pub fn clean_parts(raw_path: &str, allow_hidden: bool) -> Result<Vec<String>, Deny> {
    if raw_path.len() > MAX_PATH || !raw_path.starts_with('/') {
        return Err(Deny::NotFound);
    }
    let decoded = percent_decode_str(raw_path).decode_utf8().map_err(|_| Deny::Blocked("path is not valid text"))?;
    if decoded.contains('\0') || decoded.contains('\\') || decoded.chars().any(char::is_control) {
        return Err(Deny::Blocked("path has a forbidden character"));
    }
    let mut parts = Vec::new();
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(Deny::Blocked("path goes up a folder")),
            p if p.starts_with('.') && !allow_hidden => return Err(Deny::Blocked("hidden file")),
            // A Windows drive or stream name could re-root or alias the path.
            p if cfg!(windows) && (p.contains(':') || p.ends_with('.') || p.ends_with(' ')) => return Err(Deny::Blocked("path has a forbidden character")),
            p => parts.push(p.to_string()),
        }
    }
    Ok(parts)
}

/// The real path of what a URL path names, if it is inside `root` (already canonical).
pub async fn resolve(root: &Path, raw_path: &str, allow_hidden: bool) -> Result<PathBuf, Deny> {
    let parts = clean_parts(raw_path, allow_hidden)?;
    let mut candidate = root.to_path_buf();
    candidate.extend(&parts);
    let real = tokio::fs::canonicalize(&candidate).await.map_err(|_| Deny::NotFound)?;
    // `starts_with` compares whole path components: "/srv/share-evil" is not inside "/srv/share".
    if !real.starts_with(root) {
        return Err(Deny::Blocked("outside the shared folder"));
    }
    // A hidden folder reached through a visible link is hidden too.
    if !allow_hidden && real.strip_prefix(root).is_ok_and(|rel| rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'))) {
        return Err(Deny::Blocked("hidden file"));
    }
    Ok(real)
}

/// Open a resolved file for reading, refusing anything that is not a plain file or has changed since it was resolved.
pub async fn open_checked(root: &Path, real: &Path) -> Result<(tokio::fs::File, std::fs::Metadata), Deny> {
    let mut opts = tokio::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        // Never follow a link in the last part, and never block waiting on a pipe.
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = opts.open(real).await.map_err(|_| Deny::NotFound)?;
    let meta = file.metadata().await.map_err(|_| Deny::NotFound)?;
    if !meta.is_file() {
        return Err(Deny::Blocked("not a regular file"));
    }
    // Still the same file, still inside?
    let again = tokio::fs::canonicalize(real).await.map_err(|_| Deny::NotFound)?;
    if again != real || !again.starts_with(root) {
        return Err(Deny::Blocked("the file changed while it was being opened"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let on_disk = tokio::fs::symlink_metadata(real).await.map_err(|_| Deny::NotFound)?;
        if on_disk.file_type().is_symlink() || on_disk.dev() != meta.dev() || on_disk.ino() != meta.ino() {
            return Err(Deny::Blocked("the file changed while it was being opened"));
        }
    }
    Ok((file, meta))
}

pub fn content_type(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" | "log" | "conf" | "cfg" | "ini" | "toml" | "md" | "sh" | "rs" | "py" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "xml" => "application/xml",
        "yaml" | "yml" => "application/yaml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        "tar" => "application/x-tar",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

const HREF: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

async fn listing(root: &Path, dir: &Path, url_path: &str, allow_hidden: bool) -> String {
    let mut rows: Vec<(String, bool, u64)> = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(e)) = rd.next_entry().await {
            if rows.len() >= MAX_LISTING {
                break;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if (!allow_hidden && name.starts_with('.')) || name.contains(['\\', '\0']) {
                continue;
            }
            // What the entry really is, links followed; a link that leaves the folder is not listed.
            let Ok(real) = tokio::fs::canonicalize(e.path()).await else { continue };
            if !real.starts_with(root) {
                continue;
            }
            let Ok(meta) = tokio::fs::metadata(&real).await else { continue };
            if meta.is_dir() || meta.is_file() {
                rows.push((name, meta.is_dir(), meta.len()));
            }
        }
    }
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    let shown = if url_path.is_empty() { "/" } else { url_path };
    let mut html = format!("<!doctype html><meta charset=\"utf-8\"><title>Index of {0}</title><style>body{{font:14px system-ui;margin:2rem}}td{{padding:2px 14px 2px 0}}</style><h1>Index of {0}</h1><table>", escape(shown));
    if shown != "/" {
        html.push_str("<tr><td><a href=\"../\">../</a></td><td></td></tr>");
    }
    for (name, is_dir, len) in rows {
        let href = utf8_percent_encode(&name, HREF);
        let slash = if is_dir { "/" } else { "" };
        let size = if is_dir { String::new() } else { format!("{len} bytes") };
        html.push_str(&format!("<tr><td><a href=\"{href}{slash}\">{}{slash}</a></td><td>{size}</td></tr>", escape(&name)));
    }
    html.push_str("</table>");
    html
}

fn file_body(file: tokio::fs::File, len: u64) -> Body {
    let stream = futures_util::stream::unfold((file, len), |(mut f, left)| async move {
        if left == 0 {
            return None;
        }
        let mut buf = vec![0u8; CHUNK.min(left as usize)];
        match f.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok(Frame::data(Bytes::from(buf))), (f, left - n as u64)))
            }
            Err(e) => Some((Err(e), (f, 0))),
        }
    });
    StreamBody::new(stream).boxed()
}

const SAFE_HEADERS: [(&str, &str); 4] = [("X-Content-Type-Options", "nosniff"), ("Cache-Control", "no-store"), ("Content-Security-Policy", "sandbox"), ("Referrer-Policy", "no-referrer")];

pub async fn handle(req: Request<Incoming>, root: Arc<PathBuf>, show_listing: bool, allow_hidden: bool, shared: Arc<Shared>) -> Result<Response<Body>, Infallible> {
    let started = Instant::now();
    let method = req.method().clone();
    let raw = req.uri().path().to_string();
    let host = req.headers().get(hyper::header::HOST).and_then(|h| h.to_str().ok()).map(str::to_string);
    let (mut res, note) = answer(&method, &raw, host.as_deref(), &root, show_listing, allow_hidden).await;
    for (k, v) in SAFE_HEADERS {
        res.headers_mut().entry(k).or_insert(hyper::header::HeaderValue::from_static(v));
    }
    let size = res.headers().get(hyper::header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    shared.record(Entry {
        seq: 0,
        at_ms: now_ms(),
        method: method.to_string(),
        path: raw.chars().take(300).collect(),
        query: String::new(),
        status: res.status().as_u16(),
        size,
        duration_ms: started.elapsed().as_millis() as u64,
        content_type: None,
        headers: vec![],
        body_preview: None,
        note,
    });
    Ok(res)
}

async fn answer(method: &Method, raw: &str, host: Option<&str>, root: &Path, show_listing: bool, allow_hidden: bool) -> (Response<Body>, Option<String>) {
    if !serve::host_is_local(host) {
        return (text(421, "Misdirected request"), Some("refused: wrong Host header".into()));
    }
    if method != Method::GET && method != Method::HEAD {
        let mut r = text(405, "This server only allows GET and HEAD.");
        r.headers_mut().insert(hyper::header::ALLOW, hyper::header::HeaderValue::from_static("GET, HEAD"));
        return (r, Some("refused: read-only".into()));
    }
    let head = method == Method::HEAD;
    let real = match resolve(root, raw, allow_hidden).await {
        Ok(p) => p,
        Err(Deny::NotFound) => return (text(404, "Not found"), None),
        Err(Deny::Blocked(why)) => return (text(404, "Not found"), Some(format!("blocked: {why}"))),
    };
    let meta = match tokio::fs::metadata(&real).await {
        Ok(m) => m,
        Err(_) => return (text(404, "Not found"), None),
    };
    if meta.is_dir() {
        if !show_listing {
            return (text(404, "Not found"), Some("folder listing is off".into()));
        }
        if !raw.ends_with('/') {
            let r = Response::builder().status(301).header("Location", format!("{raw}/")).body(serve::empty()).unwrap_or_else(|_| text(404, "Not found"));
            return (r, None);
        }
        let html = listing(root, &real, raw, allow_hidden).await;
        let len = html.len();
        let body = if head { serve::empty() } else { full(html) };
        let r = Response::builder().status(200).header("Content-Type", "text/html; charset=utf-8").header("Content-Length", len).body(body).unwrap_or_else(|_| text(500, "error"));
        return (r, None);
    }
    match open_checked(root, &real).await {
        Ok((file, meta)) => {
            let len = meta.len();
            let body = if head { serve::empty() } else { file_body(file, len) };
            let r = Response::builder()
                .status(200)
                .header("Content-Type", content_type(&real))
                .header("Content-Length", len)
                .header("Accept-Ranges", "none")
                .body(body)
                .unwrap_or_else(|_| text(500, "error"));
            (r, None)
        }
        Err(Deny::NotFound) => (text(404, "Not found"), None),
        Err(Deny::Blocked(why)) => (text(404, "Not found"), Some(format!("blocked: {why}"))),
    }
}

pub async fn run(listener: TcpListener, stop: Arc<Notify>, expires: Option<tokio::time::Instant>, root: PathBuf, show_listing: bool, allow_hidden: bool, shared: Arc<Shared>) -> End {
    let root = Arc::new(root);
    let limits = Limits { max_connections: 64, connection_limit: std::time::Duration::from_secs(3600) };
    serve::serve(listener, stop, expires, limits, move |req, _peer| handle(req, root.clone(), show_listing, allow_hidden, shared.clone())).await
}
