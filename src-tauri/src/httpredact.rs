//! What may be shown or kept of an HTTP message. Headers and fields that carry credentials are replaced by a
//! marker, by default, wherever a request or response is displayed (the HTTP inspector and the webhook receiver).
//! Tauri-agnostic.

pub const HIDDEN: &str = "••• hidden •••";

/// Names that carry a credential, compared in lower case. Anything with a `token`, `secret`, `password` or `api-key`
/// in its name counts too.
const SENSITIVE_HEADERS: [&str; 10] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "x-auth-token",
    "x-csrf-token",
    "x-xsrf-token",
    "x-amz-security-token",
    "x-gitlab-token",
];

pub fn is_sensitive_header(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    SENSITIVE_HEADERS.contains(&n.as_str())
        || ["token", "secret", "password", "passwd", "api-key", "apikey", "signature"].iter().any(|m| n.contains(m))
}

/// The same headers with credential values hidden. Order and names are kept.
pub fn redact_headers<'a>(headers: impl IntoIterator<Item = (&'a str, &'a str)>) -> Vec<(String, String)> {
    headers
        .into_iter()
        .map(|(k, v)| (k.to_string(), if is_sensitive_header(k) { HIDDEN.to_string() } else { v.to_string() }))
        .collect()
}

fn is_sensitive_field(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["password", "passwd", "secret", "token", "api_key", "apikey", "api-key", "authorization", "private_key", "credential", "client_secret"].iter().any(|m| n.contains(m))
}

/// A body for display: JSON has the values of credential-looking fields hidden (at any depth); anything else goes
/// through the shared secret scrubber. The result is cut to `limit` characters.
pub fn redact_body(text: &str, limit: usize) -> String {
    let out = match serde_json::from_str::<serde_json::Value>(text) {
        Ok(mut v) => {
            hide_fields(&mut v, 0);
            serde_json::to_string_pretty(&v).unwrap_or_else(|_| crate::mask::secrets(text))
        }
        Err(_) => crate::mask::secrets(text),
    };
    if out.chars().count() > limit {
        out.chars().take(limit).collect::<String>() + "…"
    } else {
        out
    }
}

fn hide_fields(v: &mut serde_json::Value, depth: usize) {
    if depth > 32 {
        return;
    }
    match v {
        serde_json::Value::Object(map) => {
            for (k, val) in map.iter_mut() {
                if is_sensitive_field(k) {
                    *val = serde_json::Value::String(HIDDEN.into());
                } else {
                    hide_fields(val, depth + 1);
                }
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(|i| hide_fields(i, depth + 1)),
        _ => {}
    }
}

/// A query string with credential-looking values hidden, for showing a request's address.
pub fn redact_query(query: &str) -> String {
    query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((k, _)) if is_sensitive_field(k) => format!("{k}={HIDDEN}"),
            _ => pair.to_string(),
        })
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_headers_are_hidden_whatever_their_case() {
        let out = redact_headers([("Authorization", "Bearer abc"), ("COOKIE", "sid=1"), ("X-Hub-Signature-256", "sha256=ff"), ("X-Gitlab-Token", "t"), ("Content-Type", "application/json"), ("X-Custom-Api-Key", "k")]);
        let get = |n: &str| out.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).unwrap().1.clone();
        for h in ["Authorization", "Cookie", "X-Hub-Signature-256", "X-Gitlab-Token", "X-Custom-Api-Key"] {
            assert_eq!(get(h), HIDDEN, "{h}");
        }
        assert_eq!(get("Content-Type"), "application/json");
        assert_eq!(out.len(), 6);
    }

    #[test]
    fn json_fields_are_hidden_at_any_depth() {
        let body = r#"{"event":"deploy","password":"hunter2","nested":{"items":[{"api_key":"k","ok":1}],"Client_Secret":"s"}}"#;
        let out = redact_body(body, 10_000);
        assert!(!out.contains("hunter2") && !out.contains("\"k\"") && !out.contains("\"s\""), "{out}");
        assert!(out.contains("deploy") && out.contains("\"ok\": 1"));
    }

    #[test]
    fn plain_text_is_scrubbed_and_cut() {
        assert!(!redact_body("password=hunter2 rest", 100).contains("hunter2"));
        let long = "x".repeat(500);
        assert_eq!(redact_body(&long, 100).chars().count(), 101);
    }

    #[test]
    fn query_values_of_credentials_are_hidden() {
        assert_eq!(redact_query("a=1&token=abc&b=2"), format!("a=1&token={HIDDEN}&b=2"));
        assert_eq!(redact_query("plain"), "plain");
    }
}
