//! The three request formats, and the HTTP client they share. An adapter turns an already validated prompt into a body,
//! and a response into text and token counts. It never sees host facts, and nothing from an error response is passed
//! on: a server's error text could say anything.
//!
//! No tool definitions are ever sent, and a tool call in a reply is ignored.

use std::time::Duration;

use reqwest::{redirect, Client, RequestBuilder, Response};
use serde::Serialize;
use serde_json::{json, Value};

use crate::destination::Destination;
use crate::settings::{ApiMode, Profile, ProviderKind};

/// The most of any response that is read.
pub const MAX_RESPONSE: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    #[error("the provider rejected the API key")]
    Auth,
    #[error("the provider refused access (HTTP 403): this key may lack permission, or the provider may block your network or country")]
    Forbidden,
    #[error("the provider's rate limit was reached; try again later")]
    RateLimited,
    #[error("the provider does not know that model or endpoint")]
    NotFound,
    #[error("the provider refused the request (HTTP {0})")]
    Rejected(u16),
    #[error("the provider had an error (HTTP {0})")]
    Server(u16),
    #[error("the provider tried to redirect the request, which is not allowed")]
    Redirect,
    #[error("no answer within the time limit")]
    Timeout,
    #[error("could not connect to the provider")]
    Connect,
    #[error("the response was too large")]
    TooLarge,
    #[error("the response was not in the expected format")]
    Invalid,
    #[error("the model reached the answer limit before writing any answer; raise Maximum answer tokens for this provider")]
    NoRoom,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Usage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

/// What the request says: fixed instructions, and one message made of validated parts.
pub struct Prompt<'a> {
    pub system: &'a str,
    pub user: &'a str,
}

pub fn request_body(profile: &Profile, prompt: &Prompt) -> Value {
    let (model, max, stream) = (&profile.model, profile.max_response_tokens, profile.streaming);
    match profile.api_mode {
        ApiMode::OpenaiCompatible => {
            let mut body = json!({
                "model": model,
                "messages": [{"role": "system", "content": prompt.system}, {"role": "user", "content": prompt.user}],
                "stream": stream,
            });
            // OpenAI deprecated `max_tokens`; most compatible servers only know the old name.
            let key = if profile.kind == ProviderKind::Openai { "max_completion_tokens" } else { "max_tokens" };
            body[key] = json!(max);
            // Without this a streamed answer carries no token counts, and the daily budget could not count it. Mistral
            // reports them anyway and refuses fields it does not know; so may an unknown server.
            if stream && !matches!(profile.kind, ProviderKind::Mistral | ProviderKind::Custom) {
                body["stream_options"] = json!({"include_usage": true});
            }
            body
        }
        ApiMode::Anthropic => json!({
            "model": model,
            "max_tokens": max,
            "system": prompt.system,
            "messages": [{"role": "user", "content": prompt.user}],
            "stream": stream,
        }),
        ApiMode::Gemini => json!({
            "systemInstruction": {"parts": [{"text": prompt.system}]},
            "contents": [{"role": "user", "parts": [{"text": prompt.user}]}],
            "generationConfig": {"maxOutputTokens": max},
        }),
    }
}

pub fn client(destination: &Destination, timeout: Duration) -> Result<Client, ProviderError> {
    let mut b = Client::builder().redirect(redirect::Policy::none()).connect_timeout(Duration::from_secs(10).min(timeout)).timeout(timeout);
    if destination.loopback {
        // A request to this computer must never leave through a proxy, and "localhost" must mean the loopback address.
        b = b.no_proxy().resolve_to_addrs("localhost", &[([127, 0, 0, 1], 0).into(), (std::net::Ipv6Addr::LOCALHOST, 0).into()]);
    }
    b.build().map_err(|_| ProviderError::Connect)
}

pub fn authorize(request: RequestBuilder, mode: ApiMode, key: Option<&str>) -> RequestBuilder {
    let request = match mode {
        ApiMode::Anthropic => request.header("anthropic-version", "2023-06-01"),
        _ => request,
    };
    let Some(key) = key else { return request };
    let (name, value) = match mode {
        ApiMode::OpenaiCompatible => ("authorization", format!("Bearer {key}")),
        ApiMode::Anthropic => ("x-api-key", key.to_string()),
        ApiMode::Gemini => ("x-goog-api-key", key.to_string()),
    };
    match reqwest::header::HeaderValue::from_str(&value) {
        Ok(mut v) => {
            v.set_sensitive(true);
            request.header(name, v)
        }
        // A key with a line break in it cannot be a header: send without and let the provider refuse.
        Err(_) => request,
    }
}

fn transport(e: reqwest::Error) -> ProviderError {
    if e.is_timeout() {
        ProviderError::Timeout
    } else {
        ProviderError::Connect
    }
}

/// Send, and turn the status into an error that carries nothing the server wrote.
pub async fn send(request: RequestBuilder) -> Result<Response, ProviderError> {
    let response = request.send().await.map_err(transport)?;
    let status = response.status().as_u16();
    match status {
        200..=299 => Ok(response),
        300..=399 => Err(ProviderError::Redirect),
        401 => Err(ProviderError::Auth),
        // Several providers answer 403 to a whole country or network before looking at the key.
        403 => Err(ProviderError::Forbidden),
        404 => Err(ProviderError::NotFound),
        429 => Err(ProviderError::RateLimited),
        500..=599 => Err(ProviderError::Server(status)),
        _ => Err(ProviderError::Rejected(status)),
    }
}

async fn read_all(mut response: Response) -> Result<Vec<u8>, ProviderError> {
    let mut out = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        if out.len() + chunk.len() > MAX_RESPONSE {
            return Err(ProviderError::TooLarge);
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

pub async fn read_json(response: Response) -> Result<Value, ProviderError> {
    serde_json::from_slice(&read_all(response).await?).map_err(|_| ProviderError::Invalid)
}

pub fn parse_models(mode: ApiMode, body: &Value) -> Result<Vec<String>, ProviderError> {
    let (list, field) = match mode {
        ApiMode::Gemini => (&body["models"], "name"),
        _ => (&body["data"], "id"),
    };
    let mut out: Vec<String> = list
        .as_array()
        .ok_or(ProviderError::Invalid)?
        .iter()
        .filter_map(|m| m[field].as_str())
        .map(|s| s.strip_prefix("models/").unwrap_or(s).to_string())
        .filter(|s| !s.is_empty() && s.len() <= 200 && !s.chars().any(char::is_control))
        .take(500)
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// Whether the model stopped because it reached the answer limit. A model that thinks first can do so with no text.
fn hit_limit(mode: ApiMode, v: &Value) -> bool {
    match mode {
        ApiMode::OpenaiCompatible => v["choices"][0]["finish_reason"] == "length",
        // On the message itself, or in the streamed `message_delta`.
        ApiMode::Anthropic => v["stop_reason"] == "max_tokens" || v["delta"]["stop_reason"] == "max_tokens",
        ApiMode::Gemini => v["candidates"][0]["finishReason"] == "MAX_TOKENS",
    }
}

/// The text and token counts in one JSON value: a whole response, or one streamed event.
fn parse_part(mode: ApiMode, v: &Value, streamed: bool, usage: &mut Usage) -> String {
    let count = |x: &Value| x.as_u64();
    let mut set = |input: &Value, output: &Value| {
        usage.input_tokens = count(input).or(usage.input_tokens);
        usage.output_tokens = count(output).or(usage.output_tokens);
    };
    match mode {
        ApiMode::OpenaiCompatible => {
            set(&v["usage"]["prompt_tokens"], &v["usage"]["completion_tokens"]);
            let at = if streamed { "delta" } else { "message" };
            v["choices"][0][at]["content"].as_str().unwrap_or_default().to_string()
        }
        ApiMode::Anthropic => {
            // Streamed: input tokens arrive in `message_start`, output tokens in `message_delta`.
            let u = if v["type"] == "message_start" { &v["message"]["usage"] } else { &v["usage"] };
            set(&u["input_tokens"], &u["output_tokens"]);
            if streamed {
                v["delta"]["text"].as_str().unwrap_or_default().to_string()
            } else {
                v["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect()
            }
        }
        ApiMode::Gemini => {
            set(&v["usageMetadata"]["promptTokenCount"], &v["usageMetadata"]["candidatesTokenCount"]);
            v["candidates"][0]["content"]["parts"].as_array().into_iter().flatten().filter(|p| p["thought"] != true).filter_map(|p| p["text"].as_str()).collect()
        }
    }
}

/// Read an answer, streamed or not, giving each piece of text to `on_text` as it arrives. `on_text` can stop the
/// reading by returning an error.
pub async fn read_answer(
    mode: ApiMode,
    mut response: Response,
    on_text: &mut (dyn FnMut(&str) -> Result<(), ProviderError> + Send),
) -> Result<Usage, ProviderError> {
    let mut usage = Usage::default();
    let streamed = response.headers().get("content-type").and_then(|h| h.to_str().ok()).is_some_and(|h| h.starts_with("text/event-stream"));
    if !streamed {
        let body = read_json(response).await?;
        let text = parse_part(mode, &body, false, &mut usage);
        if text.is_empty() {
            return Err(if hit_limit(mode, &body) { ProviderError::NoRoom } else { ProviderError::Invalid });
        }
        on_text(&text)?;
        return Ok(usage);
    }
    let (mut pending, mut total, mut any, mut limited) = (Vec::new(), 0usize, false, false);
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        total += chunk.len();
        if total > MAX_RESPONSE {
            return Err(ProviderError::TooLarge);
        }
        pending.extend_from_slice(&chunk);
        while let Some(end) = pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = pending.drain(..=end).collect();
            let Some(data) = std::str::from_utf8(&line).ok().and_then(|l| l.trim().strip_prefix("data:")) else { continue };
            let data = data.trim();
            if data == "[DONE]" {
                continue;
            }
            let event: Value = serde_json::from_str(data).map_err(|_| ProviderError::Invalid)?;
            if event["type"] == "error" || !event["error"].is_null() {
                return Err(ProviderError::Server(200));
            }
            limited |= hit_limit(mode, &event);
            let text = parse_part(mode, &event, true, &mut usage);
            if !text.is_empty() {
                any = true;
                on_text(&text)?;
            }
        }
    }
    if any {
        Ok(usage)
    } else if limited {
        Err(ProviderError::NoRoom)
    } else {
        Err(ProviderError::Invalid)
    }
}
