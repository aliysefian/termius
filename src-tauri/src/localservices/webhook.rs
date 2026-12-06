//! The webhook receiver: answers every request with a fixed, configured reply and keeps what it received so it can
//! be inspected. It never runs anything: a request only ever becomes a line in a list.
//!
//! Credential headers and credential-looking JSON fields are hidden before anything is kept. A body is kept only if
//! capture is on, and then only a preview. A request body over the limit is refused with 413 and read no further;
//! requests over the rate limit get 429; and every request is recorded, so a delivery to the wrong path shows up too.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::{Duration, Instant};

use http_body_util::{BodyExt, Limited};
use hyper::body::Incoming;
use hyper::{Request, Response};
use tokio::net::TcpListener;
use tokio::sync::Notify;

use super::serve::{self, full, text, Body, End, Limits};
use super::{now_ms, Entry, Shared};

const PREVIEW_CHARS: usize = 16 * 1024;
const BODY_TIME: Duration = Duration::from_secs(10);

#[derive(Debug, Clone)]
pub struct Config {
    pub path: String,
    pub capture_body: bool,
    pub max_body: usize,
    pub response_status: u16,
    pub response_body: String,
}

fn reply(cfg: &Config) -> Response<Body> {
    let json = serde_json::from_str::<serde_json::Value>(&cfg.response_body).is_ok();
    Response::builder()
        .status(cfg.response_status)
        .header("Content-Type", if json { "application/json" } else { "text/plain; charset=utf-8" })
        .header("X-Content-Type-Options", "nosniff")
        .body(if cfg.response_status == 204 { serve::empty() } else { full(cfg.response_body.clone()) })
        .unwrap_or_else(|_| text(500, "error"))
}

pub async fn handle(req: Request<Incoming>, cfg: Arc<Config>, shared: Arc<Shared>) -> Result<Response<Body>, Infallible> {
    let started = Instant::now();
    let (parts, body) = req.into_parts();
    let path = parts.uri.path().to_string();
    let query = crate::httpredact::redact_query(parts.uri.query().unwrap_or(""));
    let headers = crate::httpredact::redact_headers(parts.headers.iter().filter_map(|(k, v)| Some((k.as_str(), v.to_str().ok()?))));
    let content_type = parts.headers.get(hyper::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(|s| s.chars().take(200).collect::<String>());
    let declared: Option<u64> = parts.headers.get(hyper::header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    let mut entry = Entry {
        seq: 0,
        at_ms: now_ms(),
        method: parts.method.to_string(),
        path: path.chars().take(300).collect(),
        query: query.chars().take(1000).collect(),
        status: 0,
        size: 0,
        duration_ms: 0,
        content_type,
        headers,
        body_preview: None,
        note: None,
    };
    let finish = |mut e: Entry, status: u16, res: Response<Body>| {
        e.status = status;
        e.duration_ms = started.elapsed().as_millis() as u64;
        shared.record(e);
        Ok(res)
    };

    if !shared.allow() {
        entry.note = Some("refused: too many requests".into());
        let mut r = text(429, "Too many requests");
        r.headers_mut().insert(hyper::header::RETRY_AFTER, hyper::header::HeaderValue::from_static("1"));
        return finish(entry, 429, r);
    }
    if !serve::host_is_local(parts.headers.get(hyper::header::HOST).and_then(|h| h.to_str().ok())) {
        entry.note = Some("refused: wrong Host header".into());
        return finish(entry, 421, text(421, "Misdirected request"));
    }
    if declared.is_some_and(|n| n > cfg.max_body as u64) {
        entry.size = declared.unwrap_or(0);
        entry.note = Some(format!("refused: body over the {} KB limit", cfg.max_body / 1024));
        return finish(entry, 413, text(413, "Payload too large"));
    }
    // Read at most the limit (plus nothing): a chunked body with no length is cut off the same way.
    let bytes = match tokio::time::timeout(BODY_TIME, Limited::new(body, cfg.max_body).collect()).await {
        Ok(Ok(c)) => c.to_bytes(),
        Ok(Err(_)) => {
            entry.note = Some(format!("refused: body over the {} KB limit", cfg.max_body / 1024));
            return finish(entry, 413, text(413, "Payload too large"));
        }
        Err(_) => {
            entry.note = Some("refused: the body arrived too slowly".into());
            return finish(entry, 408, text(408, "Request timeout"));
        }
    };
    entry.size = bytes.len() as u64;
    if cfg.capture_body && !bytes.is_empty() {
        let t = String::from_utf8_lossy(&bytes);
        entry.body_preview = Some(if bytes.contains(&0) { "(binary data)".to_string() } else { crate::httpredact::redact_body(&t, PREVIEW_CHARS) });
    }

    if path == "/health" && parts.method == hyper::Method::GET {
        return finish(entry, 200, Response::builder().status(200).header("Content-Type", "application/json").body(full("{\"status\":\"ok\"}")).unwrap_or_else(|_| text(500, "error")));
    }
    if path != cfg.path {
        entry.note = Some("not the configured endpoint".into());
        return finish(entry, 404, text(404, "Not found"));
    }
    finish(entry, cfg.response_status, reply(&cfg))
}

pub async fn run(listener: TcpListener, stop: Arc<Notify>, expires: Option<tokio::time::Instant>, cfg: Config, shared: Arc<Shared>) -> End {
    let cfg = Arc::new(cfg);
    let limits = Limits { max_connections: 32, connection_limit: Duration::from_secs(30) };
    serve::serve(listener, stop, expires, limits, move |req, _peer| handle(req, cfg.clone(), shared.clone())).await
}
