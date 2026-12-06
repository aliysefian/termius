//! The part the embedded HTTP servers share: accept connections on a listener until told to stop (or until the
//! service expires), a bounded number at a time, each with a time limit. Dropping out of [`serve`] closes the
//! listener and cancels every connection still open, so a stopped service leaves nothing behind.

use std::convert::Infallible;
use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{combinators::BoxBody, BodyExt, Full};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::TcpListener;
use tokio::sync::{Notify, Semaphore};
use tokio::task::JoinSet;

pub type Body = BoxBody<Bytes, std::io::Error>;

pub fn full(bytes: impl Into<Bytes>) -> Body {
    Full::new(bytes.into()).map_err(|never| match never {}).boxed()
}

pub fn empty() -> Body {
    full(Bytes::new())
}

/// How long a client may take to send its request line and headers.
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Stopped,
    Expired,
}

pub struct Limits {
    pub max_connections: usize,
    /// A connection is closed after this long however it is going.
    pub connection_limit: Duration,
}

/// Serve until `stop` is signalled or `expires` passes. Connections over the limit are closed unanswered.
pub async fn serve<H, Fut>(listener: TcpListener, stop: Arc<Notify>, expires: Option<tokio::time::Instant>, limits: Limits, handler: H) -> End
where
    H: Fn(Request<Incoming>, SocketAddr) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<Response<Body>, Infallible>> + Send + 'static,
{
    let permits = Arc::new(Semaphore::new(limits.max_connections));
    let mut conns: JoinSet<()> = JoinSet::new();
    let expiry = async {
        match expires {
            Some(t) => tokio::time::sleep_until(t).await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(expiry);
    let end = loop {
        tokio::select! {
            _ = stop.notified() => break End::Stopped,
            _ = &mut expiry => break End::Expired,
            accepted = listener.accept() => {
                let Ok((stream, peer)) = accepted else {
                    // A failed accept (too many open files, a reset) must not spin.
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                };
                while conns.try_join_next().is_some() {}
                let Ok(permit) = permits.clone().try_acquire_owned() else {
                    drop(stream);
                    continue;
                };
                let handler = handler.clone();
                let limit = limits.connection_limit;
                conns.spawn(async move {
                    let _permit = permit;
                    let svc = service_fn(move |req| handler(req, peer));
                    let conn = http1::Builder::new()
                        .timer(TokioTimer::new())
                        .header_read_timeout(HEADER_TIMEOUT)
                        .max_buf_size(64 * 1024)
                        .serve_connection(TokioIo::new(stream), svc);
                    let _ = tokio::time::timeout(limit, conn).await;
                });
            }
        }
    };
    // Close the port first, then end the connections.
    drop(listener);
    conns.shutdown().await;
    end
}

/// A plain-text answer.
pub fn text(status: u16, message: &str) -> Response<Body> {
    Response::builder()
        .status(status)
        .header("Content-Type", "text/plain; charset=utf-8")
        .header("X-Content-Type-Options", "nosniff")
        .body(full(message.to_string()))
        .unwrap_or_else(|_| Response::new(empty()))
}

/// Whether a `Host` header names this computer's loopback address. A browser tricked by DNS rebinding sends
/// another name, which is how it is told apart. No header at all (HTTP/1.0) is allowed.
pub fn host_is_local(host: Option<&str>) -> bool {
    let Some(h) = host else { return true };
    let name = if let Some(rest) = h.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        h.rsplit_once(':').filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit())).map_or(h, |(n, _)| n)
    };
    let name = name.to_ascii_lowercase();
    name == "localhost" || name == "::1" || name.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loopback_host_names_pass() {
        for h in [None, Some("127.0.0.1"), Some("127.0.0.1:8080"), Some("localhost:9"), Some("LOCALHOST"), Some("[::1]:80"), Some("[::1]")] {
            assert!(host_is_local(h), "{h:?}");
        }
        for h in ["evil.example", "evil.example:8080", "192.168.1.5", "10.0.0.1:80", "127.0.0.1.evil.com", "localhost.evil.com", ""] {
            assert!(!host_is_local(Some(h)), "{h:?}");
        }
    }
}
