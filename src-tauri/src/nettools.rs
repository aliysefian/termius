//! The network toolkit: a TCP check, DNS lookup, HTTP inspector, TLS certificate inspector and a local-port check.
//! Tauri-agnostic. Every tool takes an explicit target typed by the person, has a time limit, and bounds what it
//! keeps. Nothing here retries, and none of it changes anything on the other side.
//!
//! A successful TCP connect only means something is listening; it says nothing about the service behind it. The
//! HTTP inspector verifies TLS like any browser; a certificate that fails is reported, never skipped. The TLS
//! inspector reads a failing certificate with a second handshake that is used for display only.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio::sync::Notify;

const MIN_TIMEOUT_MS: u64 = 200;
const MAX_TIMEOUT_MS: u64 = 30_000;
/// How much of a response is kept for display.
pub const BODY_PREVIEW: usize = 256 * 1024;
/// How much of a response is read at most, to say how big it is.
const BODY_READ_LIMIT: usize = 4 * 1024 * 1024;
const MAX_REQUEST_BODY: usize = 256 * 1024;
const MAX_HEADERS: usize = 50;
const MAX_RUNS: usize = 64;

pub fn clamp_timeout(ms: u64) -> Duration {
    Duration::from_millis(ms.clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS))
}

// -- cancellation ----------------------------------------------------------------

/// Runs that can be cancelled by the id the window gave them.
#[derive(Default)]
pub struct Runs(Mutex<HashMap<String, Arc<Notify>>>);

impl Runs {
    /// Run `fut` until it finishes (`Some`) or `cancel(id)` is called (`None`). A finished run leaves nothing behind.
    pub async fn run<T>(&self, id: &str, fut: impl Future<Output = T>) -> Option<T> {
        let flag = Arc::new(Notify::new());
        {
            let mut map = self.0.lock().unwrap_or_else(|p| p.into_inner());
            if map.len() >= MAX_RUNS && !map.contains_key(id) {
                return None;
            }
            map.insert(id.to_string(), flag.clone());
        }
        let out = tokio::select! {
            v = fut => Some(v),
            _ = flag.notified() => None,
        };
        let mut map = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if map.get(id).is_some_and(|f| Arc::ptr_eq(f, &flag)) {
            map.remove(id);
        }
        out
    }

    pub fn cancel(&self, id: &str) {
        if let Some(f) = self.0.lock().unwrap_or_else(|p| p.into_inner()).get(id) {
            f.notify_one();
        }
    }
}

// -- validation ------------------------------------------------------------------

/// A host name or IP address: no spaces, no scheme, no path.
pub fn valid_target(host: &str) -> Result<(), String> {
    let h = host.trim();
    if h.is_empty() {
        return Err("Enter a host name or IP address.".into());
    }
    if h.len() > 253 || !crate::monitoring::ping::valid_host(h) || h.contains('%') {
        return Err("That is not a valid host name or IP address.".into());
    }
    Ok(())
}

fn describe(e: &(dyn std::error::Error + 'static)) -> String {
    let mut text = e.to_string();
    let mut cur = e.source();
    while let Some(inner) = cur {
        let t = inner.to_string();
        if !text.contains(&t) {
            text.push_str(": ");
            text.push_str(&t);
        }
        cur = inner.source();
    }
    text
}

// -- TCP -------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TcpResult {
    pub host: String,
    pub port: u16,
    /// Every address the name resolved to.
    pub addresses: Vec<String>,
    /// The address that accepted the connection.
    pub connected_to: Option<String>,
    pub connect_ms: Option<u64>,
    pub error: Option<String>,
}

pub async fn tcp_check(host: &str, port: u16, timeout: Duration) -> Result<TcpResult, String> {
    valid_target(host)?;
    if port == 0 {
        return Err("The port must be between 1 and 65535.".into());
    }
    let host = host.trim().to_string();
    let mut out = TcpResult { host: host.clone(), port, addresses: vec![], connected_to: None, connect_ms: None, error: None };
    let started = Instant::now();
    let addrs: Vec<std::net::SocketAddr> = match tokio::time::timeout(timeout, tokio::net::lookup_host((host.as_str(), port))).await {
        Ok(Ok(it)) => it.collect(),
        Ok(Err(e)) => {
            out.error = Some(format!("Could not resolve {host}: {e}"));
            return Ok(out);
        }
        Err(_) => {
            out.error = Some(format!("Resolving {host} timed out."));
            return Ok(out);
        }
    };
    out.addresses = addrs.iter().map(|a| a.ip().to_string()).collect();
    let mut last = None;
    for addr in addrs {
        let left = timeout.saturating_sub(started.elapsed());
        if left.is_zero() {
            last = Some(format!("No answer within {} ms.", timeout.as_millis()));
            break;
        }
        let t = Instant::now();
        match tokio::time::timeout(left, TcpStream::connect(addr)).await {
            Ok(Ok(_)) => {
                out.connected_to = Some(addr.to_string());
                out.connect_ms = Some(t.elapsed().as_millis() as u64);
                return Ok(out);
            }
            Ok(Err(e)) => last = Some(crate::neterr::connect_text(&format!("{host}:{port}"), &e)),
            Err(_) => last = Some(format!("No answer from {addr} within {} ms.", timeout.as_millis())),
        }
    }
    out.error = last.or_else(|| Some(format!("{host} did not resolve to any address.")));
    Ok(out)
}

// -- DNS -------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DnsRecordOut {
    pub name: String,
    pub ttl: u32,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DnsResult {
    pub name: String,
    pub record_type: String,
    /// `ok`, `no_records` (the name exists but has none of this type), `not_found`, or `error`.
    pub status: String,
    pub records: Vec<DnsRecordOut>,
    /// The name servers used, when the system says which.
    pub resolvers: Vec<String>,
    pub ms: u64,
    pub error: Option<String>,
}

pub fn parse_record_type(t: &str) -> Option<hickory_resolver::proto::rr::RecordType> {
    use hickory_resolver::proto::rr::RecordType as R;
    Some(match t.trim().to_ascii_uppercase().as_str() {
        "A" => R::A,
        "AAAA" => R::AAAA,
        "CNAME" => R::CNAME,
        "MX" => R::MX,
        "TXT" => R::TXT,
        "NS" => R::NS,
        _ => return None,
    })
}

pub async fn dns_lookup(name: &str, record_type: &str, timeout: Duration) -> Result<DnsResult, String> {
    let name = name.trim().trim_end_matches('.').to_string();
    valid_target(&name)?;
    let rtype = parse_record_type(record_type).ok_or_else(|| "Choose A, AAAA, CNAME, MX, TXT or NS.".to_string())?;
    let mut out = DnsResult { name: name.clone(), record_type: rtype.to_string(), status: "ok".into(), records: vec![], resolvers: vec![], ms: 0, error: None };
    let started = Instant::now();
    let (config, options) = hickory_resolver::system_conf::read_system_conf().map_err(|e| format!("Could not read the system DNS settings: {e}"))?;
    out.resolvers = config.name_servers().iter().map(|n| n.ip.to_string()).collect();
    let mut builder = hickory_resolver::TokioResolver::builder_with_config(config, hickory_resolver::net::runtime::TokioRuntimeProvider::default());
    *builder.options_mut() = options;
    builder.options_mut().timeout = timeout;
    builder.options_mut().attempts = 1;
    builder.options_mut().cache_size = 0;
    let resolver = builder.build().map_err(|e| format!("Could not start the DNS resolver: {e}"))?;
    let fqdn = format!("{name}.");
    match tokio::time::timeout(timeout + Duration::from_millis(500), resolver.lookup(fqdn.as_str(), rtype)).await {
        Ok(Ok(lookup)) => {
            out.records = lookup
                .answers()
                .iter()
                .filter(|r| r.record_type() == rtype || rtype == hickory_resolver::proto::rr::RecordType::CNAME)
                .take(200)
                .map(|r| DnsRecordOut { name: r.name.to_string(), ttl: r.ttl, data: r.data.to_string() })
                .collect();
            if out.records.is_empty() {
                out.status = "no_records".into();
            }
        }
        Ok(Err(e)) => {
            let text = describe(&e);
            let lower = text.to_ascii_lowercase();
            out.status = if lower.contains("nxdomain") || lower.contains("name does not exist") {
                "not_found".into()
            } else if lower.contains("no records found") {
                "no_records".into()
            } else {
                "error".into()
            };
            out.error = Some(text);
        }
        Err(_) => {
            out.status = "error".into();
            out.error = Some(format!("No answer within {} ms.", timeout.as_millis()));
        }
    }
    out.ms = started.elapsed().as_millis() as u64;
    Ok(out)
}

// -- HTTP ------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct HttpSpec {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub query: Vec<(String, String)>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub timeout_ms: u64,
    #[serde(default)]
    pub follow_redirects: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct HttpOut {
    pub status: u16,
    pub reason: String,
    pub version: String,
    pub headers: Vec<(String, String)>,
    pub content_type: Option<String>,
    /// The start of the body as text, with credential-looking JSON fields hidden.
    pub body_preview: String,
    pub body_truncated: bool,
    /// Bytes read. At least this many when `size_capped`.
    pub size: usize,
    pub size_capped: bool,
    pub body_is_text: bool,
    pub duration_ms: u64,
    pub final_url: String,
    pub redirected: bool,
    /// The request as sent, credentials hidden.
    pub request_headers: Vec<(String, String)>,
}

const METHODS: [&str; 6] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"];

fn header_ok(name: &str, value: &str) -> bool {
    !name.is_empty() && name.len() <= 100 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) && value.len() <= 8192 && !value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
}

pub async fn http_inspect(spec: HttpSpec) -> Result<HttpOut, String> {
    let method = spec.method.trim().to_ascii_uppercase();
    if !METHODS.contains(&method.as_str()) {
        return Err("Use GET, POST, PUT, PATCH, DELETE or HEAD.".into());
    }
    if crate::monitoring::http::target_of(spec.url.trim()).is_none() {
        return Err("Enter an http:// or https:// address without a user name or password in it.".into());
    }
    if spec.headers.len() > MAX_HEADERS || spec.query.len() > MAX_HEADERS {
        return Err("Too many headers or parameters.".into());
    }
    if let Some((k, _)) = spec.headers.iter().find(|(k, v)| !header_ok(k.trim(), v)) {
        return Err(format!("\"{}\" is not a valid header.", k.chars().take(40).collect::<String>()));
    }
    if spec.body.as_ref().is_some_and(|b| b.len() > MAX_REQUEST_BODY) {
        return Err("The request body is limited to 256 KiB.".into());
    }
    let timeout = clamp_timeout(if spec.timeout_ms == 0 { 15_000 } else { spec.timeout_ms });
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .redirect(if spec.follow_redirects { reqwest::redirect::Policy::limited(10) } else { reqwest::redirect::Policy::none() })
        .timeout(timeout)
        .user_agent(concat!("SSHVault-inspector/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("Could not start the web client: {}", e.without_url()))?;
    let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
    let mut url = reqwest::Url::parse(spec.url.trim()).map_err(|e| e.to_string())?;
    if !spec.query.is_empty() {
        url.query_pairs_mut().extend_pairs(spec.query.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    }
    let mut req = client.request(m, url);
    for (k, v) in &spec.headers {
        req = req.header(k.trim(), v);
    }
    if let Some(b) = spec.body.filter(|b| !b.is_empty() && method != "GET" && method != "HEAD") {
        req = req.body(b);
    }
    let built = req.build().map_err(|e| format!("Could not build the request: {}", e.without_url()))?;
    let request_headers = crate::httpredact::redact_headers(built.headers().iter().filter_map(|(k, v)| Some((k.as_str(), v.to_str().ok()?))));
    let started = Instant::now();
    let mut res = client.execute(built).await.map_err(|e| describe(&e.without_url()))?;
    let status = res.status();
    let version = format!("{:?}", res.version());
    let final_url = res.url().clone();
    let final_shown = {
        let mut u = final_url.clone();
        if let Some(q) = u.query().map(crate::httpredact::redact_query) {
            u.set_query(Some(&q));
        }
        u.to_string()
    };
    let requested = reqwest::Url::parse(spec.url.trim()).ok();
    let headers = crate::httpredact::redact_headers(res.headers().iter().filter_map(|(k, v)| Some((k.as_str(), v.to_str().ok()?))));
    let content_type = res.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(str::to_string);
    let mut body: Vec<u8> = Vec::new();
    let (mut size, mut capped) = (0usize, false);
    if method != "HEAD" {
        loop {
            match res.chunk().await {
                Ok(Some(c)) => {
                    size += c.len();
                    if body.len() < BODY_PREVIEW {
                        let take = (BODY_PREVIEW - body.len()).min(c.len());
                        body.extend_from_slice(&c[..take]);
                    }
                    if size >= BODY_READ_LIMIT {
                        capped = true;
                        break;
                    }
                }
                Ok(None) => break,
                Err(e) => return Err(describe(&e.without_url())),
            }
        }
    }
    let duration_ms = started.elapsed().as_millis() as u64;
    let truncated = size > body.len();
    let text = String::from_utf8_lossy(&body);
    let body_is_text = !body.contains(&0) && !text.contains('\u{fffd}') || truncated && !body.contains(&0);
    let preview = if body_is_text { crate::httpredact::redact_body(&text, BODY_PREVIEW) } else { String::new() };
    Ok(HttpOut {
        status: status.as_u16(),
        reason: status.canonical_reason().unwrap_or("").to_string(),
        version,
        headers,
        content_type,
        body_preview: preview,
        body_truncated: truncated,
        size,
        size_capped: capped,
        body_is_text,
        duration_ms,
        final_url: final_shown,
        redirected: requested.is_some_and(|r| r != final_url),
        request_headers,
    })
}

// -- TLS -------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CertOut {
    pub subject: String,
    pub issuer: String,
    pub not_before: String,
    pub not_after: String,
    /// Whole days until it ends; negative once it has.
    pub days_left: Option<i64>,
    pub dns_names: Vec<String>,
    pub serial: String,
    pub fingerprint_sha256: String,
    pub self_signed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TlsOut {
    pub host: String,
    pub port: u16,
    /// Whether the operating system's trust store accepts the chain and the name. Not the same as "not expired".
    pub verified: bool,
    pub verify_error: Option<String>,
    pub protocol: Option<String>,
    pub cipher: Option<String>,
    /// Leaf first, then what the server sent after it.
    pub chain: Vec<CertOut>,
    pub error: Option<String>,
}

pub fn describe_cert(der: &[u8]) -> Option<CertOut> {
    use x509_cert::der::Decode;
    let cert = x509_cert::Certificate::from_der(der).ok()?;
    let info = crate::certs::cert_info_from_der(der).ok()?;
    let tbs = &cert.tbs_certificate;
    let mut dns_names = Vec::new();
    if let Ok(Some((_, san))) = tbs.get::<x509_cert::ext::pkix::SubjectAltName>() {
        for n in san.0.iter().take(200) {
            match n {
                x509_cert::ext::pkix::name::GeneralName::DnsName(d) => dns_names.push(d.to_string()),
                x509_cert::ext::pkix::name::GeneralName::IpAddress(ip) => {
                    let b = ip.as_bytes();
                    if let Ok(a) = <[u8; 4]>::try_from(b) {
                        dns_names.push(std::net::Ipv4Addr::from(a).to_string());
                    } else if let Ok(a) = <[u8; 16]>::try_from(b) {
                        dns_names.push(std::net::Ipv6Addr::from(a).to_string());
                    }
                }
                _ => {}
            }
        }
    }
    let days_left = crate::monitoring::http::not_after_secs(der).map(|end| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        (end - now).div_euclid(86_400)
    });
    Some(CertOut {
        self_signed: info.subject == info.issuer,
        subject: info.subject,
        issuer: info.issuer,
        not_before: info.not_before,
        not_after: info.not_after,
        days_left,
        dns_names,
        serial: tbs.serial_number.as_bytes().iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":"),
        fingerprint_sha256: info.fingerprint,
    })
}

struct Handshake {
    protocol: Option<String>,
    cipher: Option<String>,
    chain: Vec<Vec<u8>>,
}

async fn handshake(host: &str, port: u16, mode: crate::db::TlsMode, timeout: Duration) -> Result<Handshake, String> {
    let tcp = tokio::time::timeout(timeout, TcpStream::connect((host, port)))
        .await
        .map_err(|_| format!("No answer from {host}:{port} within {} ms.", timeout.as_millis()))?
        .map_err(|e| crate::neterr::connect_text(&format!("{host}:{port}"), &e))?;
    let config = crate::db::tlsconf::client_config(mode).map_err(|e| e.to_string())?.ok_or("TLS is off")?;
    let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|_| "That name can't be used for TLS.".to_string())?;
    let tls = tokio::time::timeout(timeout, tokio_rustls::TlsConnector::from(config).connect(name, tcp))
        .await
        .map_err(|_| "The TLS handshake timed out.".to_string())?
        .map_err(|e| describe(&e))?;
    let (_, conn) = tls.get_ref();
    Ok(Handshake {
        protocol: conn.protocol_version().map(|v| v.as_str().unwrap_or("unknown").to_string()),
        cipher: conn.negotiated_cipher_suite().map(|c| format!("{:?}", c.suite())),
        chain: conn.peer_certificates().map(|c| c.iter().map(|d| d.as_ref().to_vec()).collect()).unwrap_or_default(),
    })
}

pub async fn tls_inspect(host: &str, port: u16, timeout: Duration) -> Result<TlsOut, String> {
    valid_target(host)?;
    if port == 0 {
        return Err("The port must be between 1 and 65535.".into());
    }
    let host = host.trim().to_string();
    let mut out = TlsOut { host: host.clone(), port, verified: false, verify_error: None, protocol: None, cipher: None, chain: vec![], error: None };
    let shown = match handshake(&host, port, crate::db::TlsMode::VerifyFull, timeout).await {
        Ok(h) => {
            out.verified = true;
            h
        }
        Err(why) => {
            out.verify_error = Some(why.clone());
            // Show what the server presented, for diagnosis only. Nothing is sent and the result stays "not verified".
            match handshake(&host, port, crate::db::TlsMode::Require, timeout).await {
                Ok(h) => h,
                Err(e) => {
                    out.error = Some(if e == why { why } else { e });
                    return Ok(out);
                }
            }
        }
    };
    out.protocol = shown.protocol;
    out.cipher = shown.cipher;
    out.chain = shown.chain.iter().take(10).filter_map(|d| describe_cert(d)).collect();
    Ok(out)
}

// -- local port ------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PortOut {
    pub address: String,
    pub port: u16,
    /// `available`, `in_use`, `permission_denied`, `invalid_address`.
    pub state: String,
    pub detail: String,
}

/// Whether a TCP listener could be opened on this address right now. Another program can still take the port
/// before the real listener is created, so a real listener must handle a bind failure too.
pub fn port_check(address: &str, port: u16) -> PortOut {
    let address = address.trim().to_string();
    let mut out = PortOut { address: address.clone(), port, state: "invalid_address".into(), detail: String::new() };
    if port == 0 {
        out.detail = "Choose a port between 1 and 65535.".into();
        return out;
    }
    let ip: std::net::IpAddr = if address.eq_ignore_ascii_case("localhost") { std::net::Ipv4Addr::LOCALHOST.into() } else { match address.trim_matches(['[', ']']).parse() {
        Ok(ip) => ip,
        Err(_) => {
            out.detail = "Enter an IP address such as 127.0.0.1, or localhost.".into();
            return out;
        }
    } };
    match std::net::TcpListener::bind((ip, port)) {
        Ok(_) => {
            out.state = "available".into();
            out.detail = format!("{ip}:{port} can be used.");
        }
        Err(e) => {
            (out.state, out.detail) = match e.kind() {
                std::io::ErrorKind::AddrInUse => ("in_use".into(), format!("Port {port} is already used by another program.")),
                std::io::ErrorKind::PermissionDenied => ("permission_denied".into(), format!("This account may not listen on port {port}. Ports below 1024 usually need extra rights.")),
                std::io::ErrorKind::AddrNotAvailable => ("invalid_address".into(), format!("{ip} is not an address of this computer.")),
                _ => ("invalid_address".into(), e.to_string()),
            };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn tcp_check_connects_to_a_listener_and_reports_a_closed_port() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let ok = tcp_check("127.0.0.1", port, Duration::from_secs(3)).await.unwrap();
        assert_eq!(ok.connected_to.as_deref(), Some(format!("127.0.0.1:{port}").as_str()));
        assert!(ok.error.is_none() && ok.connect_ms.is_some());
        drop(l);
        let mut closed = tcp_check("127.0.0.1", port, Duration::from_secs(3)).await.unwrap();
        // A process another test is starting can hold a copy of the closed port for a moment.
        for _ in 0..20 {
            if closed.error.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
            closed = tcp_check("127.0.0.1", port, Duration::from_secs(3)).await.unwrap();
        }
        assert!(closed.connected_to.is_none() && closed.error.is_some(), "{closed:?}");
    }

    #[tokio::test]
    async fn tcp_check_refuses_bad_input() {
        assert!(tcp_check("", 80, Duration::from_secs(1)).await.is_err());
        assert!(tcp_check("exa mple.com", 80, Duration::from_secs(1)).await.is_err());
        assert!(tcp_check("example.com", 0, Duration::from_secs(1)).await.is_err());
    }

    #[test]
    fn port_check_tells_the_cases_apart() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        assert_eq!(port_check("127.0.0.1", port).state, "in_use");
        drop(l);
        assert_eq!(port_check("127.0.0.1", port).state, "available");
        assert_eq!(port_check("not an address", 80).state, "invalid_address");
        assert_eq!(port_check("127.0.0.1", 0).state, "invalid_address");
        assert_eq!(port_check("203.0.113.77", 8080).state, "invalid_address", "an address this computer doesn't have");
    }

    #[test]
    fn record_types() {
        for t in ["a", "AAAA", "Cname", "mx", "TXT", "ns"] {
            assert!(parse_record_type(t).is_some(), "{t}");
        }
        assert!(parse_record_type("SOA").is_none());
    }

    #[tokio::test]
    async fn a_name_that_cannot_be_looked_up_is_refused_before_any_query() {
        assert!(dns_lookup("bad name", "A", Duration::from_secs(1)).await.is_err());
        assert!(dns_lookup("example.com", "SOA", Duration::from_secs(1)).await.is_err());
    }

    /// A tiny one-shot HTTP server: answers every request with `reply`.
    async fn serve(reply: &'static str) -> u16 {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                tokio::spawn(async move {
                    use tokio::io::{AsyncReadExt, AsyncWriteExt};
                    let mut buf = [0u8; 4096];
                    let _ = s.read(&mut buf).await;
                    let _ = s.write_all(reply.as_bytes()).await;
                    let _ = s.shutdown().await;
                });
            }
        });
        port
    }

    fn spec(url: String) -> HttpSpec {
        HttpSpec { method: "GET".into(), url, headers: vec![], query: vec![], body: None, timeout_ms: 3000, follow_redirects: false }
    }

    #[tokio::test]
    async fn the_inspector_reads_status_headers_and_a_redacted_body() {
        let port = serve("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nSet-Cookie: sid=SECRET\r\nContent-Length: 38\r\nConnection: close\r\n\r\n{\"ok\":true,\"token\":\"abc\",\"n\":1234567}\n").await;
        let mut s = spec(format!("http://127.0.0.1:{port}/x"));
        s.headers = vec![("Authorization".into(), "Bearer TOPSECRET".into())];
        let out = http_inspect(s).await.unwrap();
        assert_eq!(out.status, 200);
        assert_eq!(out.content_type.as_deref(), Some("application/json"));
        let all = format!("{:?}{}", out.headers, out.body_preview);
        assert!(!all.contains("SECRET") && !all.contains("abc"), "{all}");
        assert!(format!("{:?}", out.request_headers).contains(crate::httpredact::HIDDEN));
        assert!(!format!("{:?}", out.request_headers).contains("TOPSECRET"));
    }

    #[tokio::test]
    async fn the_inspector_does_not_follow_a_redirect_unless_asked() {
        let port = serve("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        let out = http_inspect(spec(format!("http://127.0.0.1:{port}/"))).await.unwrap();
        assert_eq!(out.status, 302);
    }

    #[tokio::test]
    async fn the_inspector_refuses_odd_requests_and_times_out() {
        assert!(http_inspect(HttpSpec { method: "TRACE".into(), ..spec("http://127.0.0.1:1/".into()) }).await.is_err());
        assert!(http_inspect(spec("file:///etc/passwd".into())).await.is_err());
        assert!(http_inspect(spec("http://user:pw@127.0.0.1/".into())).await.is_err());
        let mut bad = spec("http://127.0.0.1:1/".into());
        bad.headers = vec![("X-A".into(), "a\r\nB: c".into())];
        assert!(http_inspect(bad).await.is_err());
        // A server that never answers.
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let mut slow = spec(format!("http://127.0.0.1:{port}/"));
        slow.timeout_ms = 300;
        let err = http_inspect(slow).await.unwrap_err();
        assert!(!err.is_empty());
        drop(l);
    }

    #[tokio::test]
    async fn a_big_body_is_cut_and_counted() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            if let Ok((mut s, _)) = l.accept().await {
                let mut b = [0u8; 2048];
                let _ = s.read(&mut b).await;
                let n = 600 * 1024;
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {n}\r\nConnection: close\r\n\r\n").as_bytes()).await;
                let _ = s.write_all(&vec![b'a'; n]).await;
            }
        });
        let out = http_inspect(spec(format!("http://127.0.0.1:{port}/"))).await.unwrap();
        assert_eq!(out.size, 600 * 1024);
        assert!(out.body_truncated && out.body_preview.chars().count() <= BODY_PREVIEW + 1);
    }

    #[tokio::test]
    async fn tls_inspection_of_a_plain_port_reports_an_error_not_a_pass() {
        let port = serve("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").await;
        let out = tls_inspect("127.0.0.1", port, Duration::from_secs(3)).await.unwrap();
        assert!(!out.verified);
        assert!(out.error.is_some() || out.verify_error.is_some());
    }

    #[tokio::test]
    async fn a_run_can_be_cancelled_and_leaves_nothing_behind() {
        let runs = Arc::new(Runs::default());
        let r2 = runs.clone();
        let task = tokio::spawn(async move { r2.run("a", tokio::time::sleep(Duration::from_secs(30))).await });
        tokio::time::sleep(Duration::from_millis(50)).await;
        runs.cancel("a");
        assert!(task.await.unwrap().is_none());
        assert!(runs.0.lock().unwrap().is_empty());
        assert_eq!(runs.run("b", async { 7 }).await, Some(7));
    }

    // A real self-signed certificate (CN=sshvault.test) ending in 2036, made with openssl.
    const CERT_2036: &str = "MIIBhjCCASugAwIBAgIUT+0Umr7/cPQUZssNhLUnesn0sCgwCgYIKoZIzj0EAwIwGDEWMBQGA1UEAwwNc3NodmF1bHQudGVzdDAeFw0yNjEwMjgwNTQzNTlaFw0zNjEwMjUwNTQzNTlaMBgxFjAUBgNVBAMMDXNzaHZhdWx0LnRlc3QwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAAR6qB7z8q7wfmLHiCPO5+Ie6ZaZN507H2otyWZ+ngh2m25cQVOXFpOVnVz7SWHzUcj4JzwKrugSmB+sb7z+oCNKo1MwUTAdBgNVHQ4EFgQUlfn5Nl3Wy6SeDp1lglvyAtPBEQEwHwYDVR0jBBgwFoAUlfn5Nl3Wy6SeDp1lglvyAtPBEQEwDwYDVR0TAQH/BAUwAwEB/zAKBggqhkjOPQQDAgNJADBGAiEAo/GpZaNe1D02u2pNE0GaGQprJ/z3nx1OTnSyLX8muUACIQDKKE/Hodnv14084g3clPaEf/XGt9iIEwUbyn7gcuqrng==";

    #[test]
    fn a_certificate_is_described_with_its_subject_issuer_dates_and_self_signed_flag() {
        use base64::{engine::general_purpose::STANDARD as B64, Engine};
        let der = B64.decode(CERT_2036).unwrap();
        let c = describe_cert(&der).unwrap();
        assert_eq!(c.subject, "CN=sshvault.test");
        assert!(c.self_signed, "subject equals issuer");
        assert!(c.not_after.starts_with("2036-10-25"), "{}", c.not_after);
        assert!(c.days_left.unwrap() > 365, "ends in 2036");
        assert_eq!(c.fingerprint_sha256.len(), 64);
        assert!(c.dns_names.is_empty());
        assert!(describe_cert(b"not a certificate").is_none());
        assert!(describe_cert(&der[..40]).is_none());
    }

    // -- live: these use the internet, so they run only on request (`--include-ignored`) ------------------------

    #[tokio::test]
    #[ignore]
    async fn live_dns_answers_and_reports_a_missing_name() {
        let ok = dns_lookup("example.com", "A", Duration::from_secs(5)).await.unwrap();
        assert_eq!(ok.status, "ok", "{ok:?}");
        assert!(!ok.records.is_empty() && ok.records.iter().all(|r| !r.data.is_empty() && r.name.contains("example.com")), "{ok:?}");
        let txt = dns_lookup("example.com", "TXT", Duration::from_secs(5)).await.unwrap();
        assert!(txt.status == "ok" || txt.status == "no_records", "{txt:?}");
        let ns = dns_lookup("example.com", "NS", Duration::from_secs(5)).await.unwrap();
        assert_eq!(ns.status, "ok", "{ns:?}");
        let missing = dns_lookup("this-name-does-not-exist-sshvault.example.com", "A", Duration::from_secs(5)).await.unwrap();
        assert!(missing.status == "not_found" || missing.status == "no_records", "{missing:?}");
        assert!(missing.error.is_some());
    }

    #[tokio::test]
    #[ignore]
    async fn live_tls_trusts_a_real_certificate() {
        let good = tls_inspect("example.com", 443, Duration::from_secs(8)).await.unwrap();
        assert!(good.verified, "{good:?}");
        assert!(good.protocol.is_some() && !good.chain.is_empty());
        assert!(good.chain[0].days_left.is_some_and(|d| d > 0), "{good:?}");
        assert!(good.chain[0].dns_names.iter().any(|n| n.contains("example")), "{:?}", good.chain[0].dns_names);
    }

    #[tokio::test]
    #[ignore]
    async fn live_http_validates_tls_and_follows_redirects_only_when_asked() {
        let ok = http_inspect(spec("https://example.com/".into())).await.unwrap();
        assert_eq!(ok.status, 200);
        assert!(ok.body_is_text && !ok.body_preview.is_empty());
        let no_follow = http_inspect(spec("http://httpbin.org/redirect/1".into())).await;
        if let Ok(r) = no_follow {
            assert!((300..400).contains(&r.status) || r.status >= 500, "{r:?}");
        }
        let tcp = tcp_check("example.com", 443, Duration::from_secs(5)).await.unwrap();
        assert!(tcp.connected_to.is_some() && !tcp.addresses.is_empty());
        let refused = tcp_check("example.com", 81, Duration::from_millis(800)).await.unwrap();
        assert!(refused.connected_to.is_none() && refused.error.is_some());
    }

    /// A TLS server on loopback with a freshly made self-signed certificate (names: localhost, 127.0.0.1), or `None`
    /// when `openssl` is not installed. It accepts handshakes until the returned task is dropped with the runtime.
    async fn self_signed_server() -> Option<u16> {
        let dir = std::env::temp_dir().join(format!("sshvault-tls-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).ok()?;
        let (key, crt) = (dir.join("k.pem"), dir.join("c.pem"));
        let made = std::process::Command::new("openssl")
            .args(["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-days", "30", "-subj", "/CN=sshvault-local-test", "-addext", "subjectAltName=DNS:localhost,IP:127.0.0.1", "-keyout"])
            .arg(&key)
            .arg("-out")
            .arg(&crt)
            .output()
            .ok()?;
        if !made.status.success() {
            return None;
        }
        let der = |args: &[&str], input: &std::path::Path| -> Option<Vec<u8>> {
            let o = std::process::Command::new("openssl").args(args).arg("-in").arg(input).output().ok()?;
            o.status.success().then_some(o.stdout)
        };
        let cert = der(&["x509", "-outform", "DER"], &crt)?;
        let pkcs8 = der(&["pkcs8", "-topk8", "-nocrypt", "-outform", "DER"], &key)?;
        let _ = rustls::crypto::ring::default_provider().install_default();
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .ok()?
            .with_no_client_auth()
            .with_single_cert(vec![rustls::pki_types::CertificateDer::from(cert)], rustls::pki_types::PrivateKeyDer::try_from(pkcs8).ok()?)
            .ok()?;
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.ok()?;
        let port = l.local_addr().ok()?.port();
        tokio::spawn(async move {
            while let Ok((s, _)) = l.accept().await {
                let a = acceptor.clone();
                tokio::spawn(async move {
                    use tokio::io::{AsyncReadExt, AsyncWriteExt};
                    if let Ok(mut tls) = a.accept(s).await {
                        let mut buf = [0u8; 1024];
                        let _ = tls.read(&mut buf).await;
                        let _ = tls.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").await;
                        let _ = tls.shutdown().await;
                    }
                });
            }
        });
        Some(port)
    }

    #[tokio::test]
    async fn an_untrusted_certificate_is_shown_but_never_called_trusted_or_skipped() {
        let Some(port) = self_signed_server().await else {
            eprintln!("openssl is not installed: skipping");
            return;
        };
        let out = tls_inspect("localhost", port, Duration::from_secs(5)).await.unwrap();
        assert!(!out.verified, "a self-signed certificate must not be trusted: {out:?}");
        assert!(out.verify_error.is_some() && out.error.is_none(), "{out:?}");
        assert!(out.protocol.as_deref().is_some_and(|p| p.contains("1.3") || p.contains("1_3") || p.contains("TLS")), "{:?}", out.protocol);
        let leaf = &out.chain[0];
        assert!(leaf.self_signed && leaf.subject.contains("sshvault-local-test"), "{leaf:?}");
        assert!(leaf.dns_names.iter().any(|n| n == "localhost") && leaf.dns_names.iter().any(|n| n == "127.0.0.1"), "{:?}", leaf.dns_names);
        assert!(leaf.days_left.is_some_and(|d| (28..=30).contains(&d)), "not expired, but still not trusted: {leaf:?}");
        // The HTTP inspector verifies too: the same server is refused, never silently accepted.
        let err = http_inspect(spec(format!("https://localhost:{port}/"))).await.unwrap_err();
        assert!(!err.is_empty(), "an invalid certificate must fail the request");
    }


    #[test]
    fn target_validation() {
        assert!(valid_target("example.com").is_ok() && valid_target("10.0.0.1").is_ok() && valid_target("::1").is_ok());
        for bad in ["", " ", "a b", "http://x", "x/y", "-x", "fe80::1%eth0"] {
            assert!(valid_target(bad).is_err(), "{bad:?}");
        }
    }
}
