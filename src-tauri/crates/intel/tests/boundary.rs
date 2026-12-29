//! The boundary against a real (loopback) HTTP server that records every byte it is sent. `CANARY` strings stand for
//! things that must never arrive.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sshvault_intel::destination::Destination;
use sshvault_intel::gateway::{Gateway, GatewayError, Preset, Preview, Question};
use sshvault_intel::providers::ProviderError;
use sshvault_intel::rules::{HostFacts, Reading};
use sshvault_intel::secrets::{SecretError, SecretStore, StoredKey};
use sshvault_intel::settings::{ApiMode, PrivacyProfile, Profile, ProviderKind, Settings};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use uuid::Uuid;
use zeroize::Zeroizing;

const KEY: &str = "sk-CANARYKEY0123456789abcdef";
const IDENTITIES: [&str; 3] = ["CANARY-HOSTNAME.corp", "203.0.113.77", "canaryuser"];

#[derive(Default)]
struct Keys(Mutex<HashMap<Uuid, (String, String)>>);

impl SecretStore for Keys {
    fn set(&self, id: Uuid, k: &StoredKey) -> Result<(), SecretError> {
        self.0.lock().unwrap().insert(id, (k.origin.clone(), k.key.to_string()));
        Ok(())
    }
    fn get(&self, id: Uuid) -> Result<Option<StoredKey>, SecretError> {
        Ok(self.0.lock().unwrap().get(&id).map(|(o, k)| StoredKey { origin: o.clone(), key: Zeroizing::new(k.clone()) }))
    }
    fn delete(&self, id: Uuid) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(&id);
        Ok(())
    }
}

/// Answers every connection with `response`, or never if it is empty. Returns the address and the requests seen.
async fn server(response: String) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            let (log, response) = (Arc::clone(&log), response.clone());
            tokio::spawn(async move {
                let mut data = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    data.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&data).to_string();
                    let Some(head) = text.find("\r\n\r\n") else {
                        if n == 0 {
                            return;
                        }
                        continue;
                    };
                    let length: usize = text.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse().ok())).unwrap_or(0);
                    if data.len() >= head + 4 + length || n == 0 {
                        log.lock().unwrap().push(text);
                        break;
                    }
                }
                if response.is_empty() {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                }
                let _ = s.write_all(response.as_bytes()).await;
            });
        }
    });
    (addr, seen)
}

fn http(status: &str, content_type: &str, body: &str) -> String {
    format!("HTTP/1.1 {status}\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len())
}
fn ok(body: &str) -> String {
    http("200 OK", "application/json", body)
}
const OPENAI_OK: &str = r#"{"choices":[{"message":{"content":"All fine."}}],"usage":{"prompt_tokens":11,"completion_tokens":3}}"#;

fn setup(base: &str, mode: ApiMode, kind: ProviderKind) -> (Gateway, Settings, Uuid) {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let profile = Profile { id: Uuid::new_v4(), name: "test".into(), kind, api_mode: mode, base_url: base.into(), model: "m1".into(), timeout_secs: 10, max_response_tokens: 100, streaming: false, enabled: true, reviewed: false };
    let id = profile.id;
    let gateway = Gateway::new(Arc::new(Keys::default()));
    gateway.set_key(&profile, Zeroizing::new(KEY.into())).unwrap();
    let settings = Settings { ai_enabled: true, external_ai_enabled: true, providers: vec![profile], requests_per_minute: 60, ..Default::default() };
    (gateway, settings, id)
}

fn facts() -> Vec<(Uuid, HostFacts)> {
    vec![(Uuid::new_v4(), HostFacts { reading: Reading::Ok, cpu_pct: Some(93.3), memory_pct: Some(41.7), disk_pct: Some(91.2), ..Default::default() })]
}

fn prepare(g: &Gateway, s: &Settings, id: Uuid) -> Result<Preview, GatewayError> {
    let ids: Vec<String> = IDENTITIES.iter().map(|s| s.to_string()).collect();
    g.prepare(s, id, &facts(), &Question::Preset(Preset::Summary), &ids)
}

async fn run(g: &Gateway, s: &Settings, preview: &Preview) -> (Result<String, GatewayError>, String) {
    let shown = Mutex::new(String::new());
    let (_, r) = g.send(s, preview.id, true, 0, &|t| shown.lock().unwrap().push_str(t)).await;
    let shown = shown.lock().unwrap().clone();
    (r.map(|a| a.text), shown)
}

#[tokio::test]
async fn what_is_shown_is_what_is_sent_and_holds_no_identity_figure_or_key() {
    let (addr, seen) = server(ok(OPENAI_OK)).await;
    let (g, s, id) = setup(&addr, ApiMode::OpenaiCompatible, ProviderKind::Sub2api);
    let preview = prepare(&g, &s, id).unwrap();
    assert_eq!(run(&g, &s, &preview).await.0.unwrap(), "All fine.");
    let request = seen.lock().unwrap()[0].clone();
    let (head, body) = request.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("POST /v1/chat/completions "), "{head}");
    assert_eq!(body, preview.payload);
    assert!(head.contains(&format!("Bearer {KEY}")));
    assert!(!body.contains(KEY));
    for secret in IDENTITIES {
        assert!(!request.contains(secret), "{secret}");
    }
    assert!(!body.contains(&preview.references[0].1.to_string()), "the saved host's id stays here");
    assert!(body.contains(preview.references[0].0.as_str()));
    // Strict: rules that fired, no figures at all.
    assert!(body.contains("disk_full") && !body.contains("_percent"), "{body}");
    // Single use.
    assert!(matches!(run(&g, &s, &preview).await.0, Err(GatewayError::Expired)));
}

#[test]
fn the_context_has_only_known_words_numbers_and_references() {
    let (g, mut s, id) = setup("https://api.example.com", ApiMode::OpenaiCompatible, ProviderKind::Openai);
    s.privacy_profile = PrivacyProfile::InfrastructureHealth;
    let body: serde_json::Value = serde_json::from_str(&prepare(&g, &s, id).unwrap().payload).unwrap();
    let user = body["messages"][1]["content"].as_str().unwrap();
    let context: serde_json::Value = serde_json::from_str(user.lines().nth(1).unwrap()).unwrap();
    let allowed = ["healthy", "warning", "critical", "offline", "cpu", "memory", "disk", "load", "cpu_high", "disk_full"];
    fn walk(v: &serde_json::Value, allowed: &[&str]) {
        match v {
            serde_json::Value::String(s) => assert!(allowed.contains(&s.as_str()) || (s.starts_with("host_") && s.len() == 13), "unexpected text: {s}"),
            serde_json::Value::Number(n) => assert!(n.as_u64().is_some_and(|n| n <= 1000 && (n % 5 == 0 || n == 1)), "too precise: {n}"),
            serde_json::Value::Array(a) => a.iter().for_each(|v| walk(v, allowed)),
            serde_json::Value::Object(o) => o.values().for_each(|v| walk(v, allowed)),
            _ => panic!("unexpected value {v}"),
        }
    }
    walk(&context, &allowed);
}

#[tokio::test]
async fn switched_off_means_nothing_is_contacted() {
    let (addr, seen) = server(ok(OPENAI_OK)).await;
    let (g, mut s, id) = setup(&addr, ApiMode::OpenaiCompatible, ProviderKind::Custom);
    let preview = prepare(&g, &s, id).unwrap();
    s.ai_enabled = false;
    assert!(matches!(prepare(&g, &s, id), Err(GatewayError::AiDisabled)));
    assert!(matches!(g.list_models(&s, id).await, Err(GatewayError::AiDisabled)));
    assert!(matches!(run(&g, &s, &preview).await.0, Err(GatewayError::AiDisabled)));
    // A gateway on this computer is still external: it may forward.
    (s.ai_enabled, s.external_ai_enabled) = (true, false);
    assert!(matches!(prepare(&g, &s, id), Err(GatewayError::ExternalDisabled)));
    s.providers[0].kind = ProviderKind::Ollama;
    assert!(!prepare(&g, &s, id).unwrap().external);
    s.providers[0].model = "big:120b-cloud".into();
    assert!(matches!(prepare(&g, &s, id), Err(GatewayError::ExternalDisabled)));
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn approval_and_an_unchanged_destination_are_required() {
    let (addr, seen) = server(ok(OPENAI_OK)).await;
    let (g, mut s, id) = setup(&addr, ApiMode::OpenaiCompatible, ProviderKind::Custom);
    s.approve_every_request = false;
    let preview = prepare(&g, &s, id).unwrap();
    assert!(preview.requires_approval, "first external request to a new provider");
    let (_, r) = g.send(&s, preview.id, false, 0, &|_| {}).await;
    assert!(matches!(r, Err(GatewayError::ApprovalRequired)));
    s.providers[0].model = "another".into();
    assert!(matches!(run(&g, &s, &preview).await.0, Err(GatewayError::Expired)));
    // A new address does not get the old key.
    let (other, other_seen) = server(ok(OPENAI_OK)).await;
    s.providers[0].base_url = other;
    assert!(matches!(prepare(&g, &s, id), Err(GatewayError::KeyForOtherDestination)));
    assert!(matches!(g.list_models(&s, id).await, Err(GatewayError::KeyForOtherDestination)));
    assert!(seen.lock().unwrap().is_empty() && other_seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn redirects_are_not_followed_and_error_bodies_are_not_passed_on() {
    let (target, target_seen) = server(ok(OPENAI_OK)).await;
    let redirect = format!("HTTP/1.1 307 Temporary Redirect\r\nlocation: {target}/v1/chat/completions\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
    let (addr, _) = server(redirect).await;
    let (g, s, id) = setup(&addr, ApiMode::OpenaiCompatible, ProviderKind::Custom);
    let p = prepare(&g, &s, id).unwrap();
    assert!(matches!(run(&g, &s, &p).await.0, Err(GatewayError::Provider(ProviderError::Redirect))));
    assert!(target_seen.lock().unwrap().is_empty());

    let (addr, _) = server(http("401 Unauthorized", "application/json", &format!("{{\"error\":\"bad key {KEY}\"}}"))).await;
    let (g, s, id) = setup(&addr, ApiMode::OpenaiCompatible, ProviderKind::Custom);
    let p = prepare(&g, &s, id).unwrap();
    let e = run(&g, &s, &p).await.0.unwrap_err();
    assert_eq!(e.code(), "provider_auth");
    assert!(!e.to_string().contains(KEY) && !format!("{e:?}").contains(KEY));
}

#[tokio::test]
async fn a_reply_that_echoes_the_key_is_withheld_even_when_split_over_events() {
    let (a, b) = KEY.split_at(10);
    let body = format!("data: {{\"choices\":[{{\"delta\":{{\"content\":\"the key is {a}\"}}}}]}}\n\ndata: {{\"choices\":[{{\"delta\":{{\"content\":\"{b}\"}}}}]}}\n\ndata: [DONE]\n\n");
    let (addr, _) = server(http("200 OK", "text/event-stream", &body)).await;
    let (g, mut s, id) = setup(&addr, ApiMode::OpenaiCompatible, ProviderKind::Custom);
    s.providers[0].streaming = true;
    let p = prepare(&g, &s, id).unwrap();
    let (r, shown) = run(&g, &s, &p).await;
    assert!(matches!(r, Err(GatewayError::KeyEchoed)));
    assert!(!shown.contains(a), "{shown}");
}

#[tokio::test]
async fn anthropic_and_gemini_formats_stream_and_report_usage() {
    for (mode, kind, path, header, events) in [
        (ApiMode::Anthropic, ProviderKind::Anthropic, "POST /v1/messages ", "x-api-key", vec![
            r#"{"type":"message_start","message":{"usage":{"input_tokens":7,"output_tokens":1}}}"#,
            r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hel"}}"#,
            r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"lo"}}"#,
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":2}}"#,
        ]),
        (ApiMode::Gemini, ProviderKind::Gemini, "POST /v1beta/models/m1:streamGenerateContent?alt=sse ", "x-goog-api-key", vec![
            r#"{"candidates":[{"content":{"parts":[{"text":"Hel"}]}}]}"#,
            r#"{"candidates":[{"content":{"parts":[{"text":"lo"}]}}],"usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":2}}"#,
        ]),
    ] {
        let body: String = events.iter().map(|e| format!("data: {e}\r\n\r\n")).collect();
        let (addr, seen) = server(http("200 OK", "text/event-stream", &body)).await;
        let (g, mut s, id) = setup(&addr, mode, kind);
        s.providers[0].streaming = true;
        let p = prepare(&g, &s, id).unwrap();
        let (_, r) = g.send(&s, p.id, true, 0, &|_| {}).await;
        let a = r.unwrap();
        assert_eq!((a.text.as_str(), a.usage.input_tokens, a.usage.output_tokens), ("Hello", Some(7), Some(2)), "{mode:?}");
        let request = seen.lock().unwrap()[0].clone();
        assert!(request.starts_with(path) && request.contains(header), "{request}");
        assert!(!request.contains("\"tools\""));
    }
}

/// Streaming is the default, so the daily budget depends on asking for the counts.
#[tokio::test]
async fn a_streamed_answer_asks_for_and_reports_token_counts() {
    // The counts come in a last event with no choices.
    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":11,\"completion_tokens\":3}}\n\ndata: [DONE]\n\n";
    for (kind, asks) in [(ProviderKind::Sub2api, true), (ProviderKind::Openai, true), (ProviderKind::Ollama, true), (ProviderKind::Mistral, false), (ProviderKind::Custom, false)] {
        let (addr, seen) = server(http("200 OK", "text/event-stream", body)).await;
        let (g, mut s, id) = setup(&addr, ApiMode::OpenaiCompatible, kind);
        s.providers[0].streaming = true;
        let p = prepare(&g, &s, id).unwrap();
        let (_, r) = g.send(&s, p.id, true, 0, &|_| {}).await;
        assert_eq!(r.unwrap().usage.output_tokens, Some(3));
        assert_eq!(seen.lock().unwrap()[0].contains("include_usage"), asks, "{kind:?}");
    }
}

/// A provider that blocks a country or network answers 403 whatever the key is, so it must not be called a bad key.
#[tokio::test]
async fn a_403_is_not_reported_as_a_bad_key() {
    let (addr, _) = server(http("403 Forbidden", "application/json", r#"{"error":{"type":"forbidden","message":"Request not allowed"}}"#)).await;
    let (g, s, id) = setup(&addr, ApiMode::Anthropic, ProviderKind::Anthropic);
    let e = g.list_models(&s, id).await.unwrap_err();
    assert_eq!(e.code(), "provider_forbidden");
    assert!(e.to_string().contains("network or country"), "{e}");
}

/// A model that thinks first can use the whole limit with no answer; the person is told what to change.
#[tokio::test]
async fn an_answer_limit_used_up_before_any_text_says_so() {
    for (mode, kind, whole, event) in [
        (ApiMode::OpenaiCompatible, ProviderKind::Openai, r#"{"choices":[{"message":{"content":""},"finish_reason":"length"}]}"#, r#"{"choices":[{"delta":{},"finish_reason":"length"}]}"#),
        (ApiMode::Anthropic, ProviderKind::Anthropic, r#"{"content":[{"type":"thinking","thinking":"hm"}],"stop_reason":"max_tokens"}"#, r#"{"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":100}}"#),
        (ApiMode::Gemini, ProviderKind::Gemini, r#"{"candidates":[{"content":{"parts":[{"text":"hm","thought":true}]},"finishReason":"MAX_TOKENS"}]}"#, r#"{"candidates":[{"finishReason":"MAX_TOKENS"}]}"#),
    ] {
        for (streaming, response) in [(false, ok(whole)), (true, http("200 OK", "text/event-stream", &format!("data: {event}\n\n")))] {
            let (addr, _) = server(response).await;
            let (g, mut s, id) = setup(&addr, mode, kind);
            s.providers[0].streaming = streaming;
            let p = prepare(&g, &s, id).unwrap();
            assert!(matches!(run(&g, &s, &p).await.0, Err(GatewayError::Provider(ProviderError::NoRoom))), "{mode:?} {streaming}");
        }
    }
}

#[tokio::test]
async fn models_are_discovered_and_bad_responses_are_refused() {
    let (addr, seen) = server(ok(r#"{"data":[{"id":"b"},{"id":"a"},{"id":"bad\nid"}]}"#)).await;
    let (g, s, id) = setup(&addr, ApiMode::OpenaiCompatible, ProviderKind::Sub2api);
    assert_eq!(g.list_models(&s, id).await.unwrap(), ["a", "b"]);
    assert!(seen.lock().unwrap()[0].starts_with("GET /v1/models "));

    let huge = format!("{{\"choices\":[{{\"message\":{{\"content\":\"{}\"}}}}]}}", "x".repeat(2 * 1024 * 1024));
    for (body, expected) in [(huge.as_str(), ProviderError::TooLarge), ("<html>", ProviderError::Invalid)] {
        let (addr, _) = server(ok(body)).await;
        let (g, s, id) = setup(&addr, ApiMode::OpenaiCompatible, ProviderKind::Custom);
        let p = prepare(&g, &s, id).unwrap();
        match run(&g, &s, &p).await.0 {
            Err(GatewayError::Provider(e)) => assert_eq!(e, expected),
            other => panic!("{other:?}"),
        }
    }
}

#[tokio::test]
async fn revoking_cancels_the_request_in_flight() {
    let (addr, seen) = server(String::new()).await;
    let (g, s, id) = setup(&addr, ApiMode::OpenaiCompatible, ProviderKind::Custom);
    let g = Arc::new(g);
    let p = prepare(&g, &s, id).unwrap();
    let other = prepare(&g, &s, id).unwrap();
    let (g2, s2) = (Arc::clone(&g), s.clone());
    let sending = tokio::spawn(async move { g2.send(&s2, p.id, true, 0, &|_| {}).await.1.map(|a| a.text) });
    while seen.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    g.revoke_all();
    let r = tokio::time::timeout(Duration::from_secs(5), sending).await.unwrap().unwrap();
    assert!(matches!(r, Err(GatewayError::Cancelled)));
    assert!(matches!(run(&g, &s, &other).await.0, Err(GatewayError::Expired)));
}

#[test]
fn free_text_limits_and_budget() {
    let (g, mut s, id) = setup("https://api.example.com", ApiMode::OpenaiCompatible, ProviderKind::Openai);
    let ask = |s: &Settings, t: &str| g.prepare(s, id, &facts(), &Question::Text(t.into()), &["canaryuser".to_string()]);
    assert!(matches!(ask(&s, "anything"), Err(GatewayError::FreeTextDisabled)));
    s.allow_free_text = true;
    for bad in ["ssh canaryuser is failing", "my password: hunter2", KEY] {
        assert!(matches!(ask(&s, bad), Err(GatewayError::Blocked(_))), "{bad}");
    }
    assert!(matches!(g.prepare(&s, id, &[(Uuid::new_v4(), HostFacts::default())], &Question::Preset(Preset::Summary), &[]), Err(GatewayError::NothingToShare)));
    assert!(matches!(g.prepare(&s, Uuid::new_v4(), &facts(), &Question::Preset(Preset::Summary), &[]), Err(GatewayError::UnknownProvider)));
}

#[tokio::test]
async fn rate_limit_and_daily_budget_refuse() {
    let (addr, _) = server(ok(OPENAI_OK)).await;
    let (g, mut s, id) = setup(&addr, ApiMode::OpenaiCompatible, ProviderKind::Custom);
    s.daily_token_budget = Some(100);
    let p = prepare(&g, &s, id).unwrap();
    assert!(matches!(g.send(&s, p.id, true, 100, &|_| {}).await.1, Err(GatewayError::Budget)));
    s.daily_token_budget = None;
    s.requests_per_minute = 1;
    let (a, b) = (prepare(&g, &s, id).unwrap(), prepare(&g, &s, id).unwrap());
    assert!(run(&g, &s, &a).await.0.is_ok());
    assert!(matches!(run(&g, &s, &b).await.0, Err(GatewayError::RateLimited)));
}

#[test]
fn defaults_are_off_and_a_damaged_file_means_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let s = Settings::load(dir.path());
    assert!(!s.ai_enabled && !s.external_ai_enabled && !s.allow_free_text && s.privacy_profile == PrivacyProfile::Strict);
    std::fs::write(dir.path().join("settings.json"), "{ai_enabled: true").unwrap();
    assert_eq!(Settings::load(dir.path()), Settings::default());
    assert!(Destination::parse("http://10.0.0.1", ApiMode::OpenaiCompatible).is_err());
}
