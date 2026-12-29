//! Where a request may go. Remote destinations need HTTPS; plain HTTP is only for this computer. Redirects are never
//! followed (see `providers`), so a key cannot be bounced to another origin.

use std::net::IpAddr;

use reqwest::Url;

use crate::settings::{ApiMode, Profile};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DestinationError {
    #[error("the address is not a valid URL")]
    Invalid,
    #[error("only https is allowed (http only for this computer: localhost or 127.0.0.1)")]
    NotHttps,
    #[error("the address must not contain a user name, password, query or fragment")]
    Extras,
    #[error("that address range is not allowed")]
    Forbidden,
    #[error("the model ID contains characters that are not allowed")]
    Model,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    /// The base URL without a trailing version segment or endpoint.
    root: String,
    origin: String,
    pub loopback: bool,
    mode: ApiMode,
}

impl Destination {
    pub fn parse(base_url: &str, mode: ApiMode) -> Result<Self, DestinationError> {
        let url = Url::parse(base_url.trim()).map_err(|_| DestinationError::Invalid)?;
        let host = url.host_str().ok_or(DestinationError::Invalid)?.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
        let ip: Option<IpAddr> = host.parse().ok();
        let loopback = host == "localhost" || ip.is_some_and(|ip| ip.is_loopback());
        match url.scheme() {
            "https" => {}
            "http" if loopback => {}
            "http" => return Err(DestinationError::NotHttps),
            _ => return Err(DestinationError::Invalid),
        }
        if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
            return Err(DestinationError::Extras);
        }
        let forbidden = match ip {
            Some(IpAddr::V4(v)) => v.is_link_local() || v.is_unspecified() || v.is_broadcast() || v.is_multicast(),
            Some(IpAddr::V6(v)) => v.is_unspecified() || v.is_multicast() || (v.segments()[0] & 0xffc0) == 0xfe80 || v.to_ipv4_mapped().is_some(),
            None => false,
        };
        if forbidden {
            return Err(DestinationError::Forbidden);
        }
        let origin = url.origin().ascii_serialization();
        // People paste the base URL with or without `/v1`, or a whole endpoint: all of them must end up the same.
        let mut root = url.as_str().trim_end_matches('/').to_string();
        for suffix in ["/chat/completions", "/messages", "/models"] {
            if let Some(r) = root.strip_suffix(suffix) {
                root = r.to_string();
            }
        }
        let version = match mode {
            ApiMode::Gemini => "/v1beta",
            ApiMode::OpenaiCompatible | ApiMode::Anthropic => "/v1",
        };
        while let Some(r) = root.strip_suffix(version) {
            root = r.to_string();
        }
        Ok(Self { root, origin, loopback, mode })
    }

    pub fn of(profile: &Profile) -> Result<Self, DestinationError> {
        Self::parse(&profile.base_url, profile.api_mode)
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn models_url(&self) -> String {
        match self.mode {
            // The default page holds only 50 models.
            ApiMode::Gemini => format!("{}/v1beta/models?pageSize=1000", self.root),
            _ => format!("{}/v1/models", self.root),
        }
    }

    pub fn completion_url(&self, model: &str, stream: bool) -> Result<String, DestinationError> {
        Ok(match self.mode {
            ApiMode::OpenaiCompatible => format!("{}/v1/chat/completions", self.root),
            ApiMode::Anthropic => format!("{}/v1/messages", self.root),
            ApiMode::Gemini => {
                // The model is part of the path here, so it must not be able to change the path.
                let model = model.strip_prefix("models/").unwrap_or(model);
                if model.is_empty() || model.contains("..") || !model.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)) {
                    return Err(DestinationError::Model);
                }
                let verb = if stream { "streamGenerateContent?alt=sse" } else { "generateContent" };
                format!("{}/v1beta/models/{model}:{verb}", self.root)
            }
        })
    }
}

/// Whether a request to this profile stays on this computer. A gateway on this computer does not count: it may forward
/// to anyone. Neither does an Ollama "cloud" model.
pub fn stays_on_this_computer(profile: &Profile, destination: &Destination) -> bool {
    destination.loopback && profile.kind.runs_models() && !profile.model.ends_with("cloud")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_urls_are_normalised_without_doubling_v1() {
        for base in ["https://s.example.com", "https://s.example.com/", "https://s.example.com/v1", "https://s.example.com/v1/", "https://s.example.com/v1/v1", "https://s.example.com/v1/chat/completions"] {
            let d = Destination::parse(base, ApiMode::OpenaiCompatible).unwrap();
            assert_eq!(d.models_url(), "https://s.example.com/v1/models", "{base}");
        }
        let d = Destination::parse("https://api.groq.com/openai/v1", ApiMode::OpenaiCompatible).unwrap();
        assert_eq!(d.completion_url("m", false).unwrap(), "https://api.groq.com/openai/v1/chat/completions");
    }

    #[test]
    fn unsafe_destinations_are_refused() {
        let p = |u| Destination::parse(u, ApiMode::OpenaiCompatible).map(|_| ());
        assert_eq!(p("http://example.com"), Err(DestinationError::NotHttps));
        assert_eq!(p("http://192.168.1.5:8080"), Err(DestinationError::NotHttps));
        assert_eq!(p("http://localhost.example.com"), Err(DestinationError::NotHttps));
        assert_eq!(p("https://user:pw@example.com"), Err(DestinationError::Extras));
        assert_eq!(p("https://example.com?key=1"), Err(DestinationError::Extras));
        assert_eq!(p("https://169.254.169.254"), Err(DestinationError::Forbidden));
        assert_eq!(p("file:///etc/passwd"), Err(DestinationError::Invalid));
        assert_eq!(p("http://127.0.0.1:11434"), Ok(()));
        assert_eq!(p("http://[::1]:1234"), Ok(()));
        let g = Destination::parse("https://g.example.com", ApiMode::Gemini).unwrap();
        assert_eq!(g.completion_url("../../x", false), Err(DestinationError::Model));
    }
}
