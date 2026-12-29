//! The one way out. A request is **prepared** (checked, built into bytes, and kept here), shown to the person, and then
//! **sent** by its id: what goes on the wire is exactly what was shown, and the caller cannot supply or change it.
//!
//! Everything fails closed: AI off, external AI off, an unknown or disabled profile, a destination that changed, an
//! expired or already used id, a screening hit, a limit: each one refuses the request.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::contract::{SafeContext, MAX_HOSTS};
use crate::destination::{stays_on_this_computer, Destination, DestinationError};
use crate::identity::{HostRef, IdentityMap};
use crate::providers::{self, Prompt, ProviderError, Usage};
use crate::rules::{assess, HostFacts};
use crate::screen::{self, Reason};
use crate::secrets::{SecretError, SecretStore, StoredKey};
use crate::settings::{PrivacyProfile, Profile, Settings};

/// A prepared request that is not sent within this time is dropped.
const PREPARED_TTL: Duration = Duration::from_secs(300);
const MAX_PREPARED: usize = 4;
const MAX_PAYLOAD: usize = 64 * 1024;

/// Guidance for the model. It is **not** a security control: the model receives nothing that needs protecting and can do
/// nothing but answer in text.
const SYSTEM: &str = "You analyse health summaries of servers. You are given a JSON summary and a question. Hosts are \
identified only by opaque references such as host_1a2b3c4d; refer to them by those. Answer with: a short summary, the \
observed evidence, likely causes (marked as hypotheses), your confidence, and what to investigate. Do not claim a cause \
is confirmed. You cannot run commands or access anything.";

#[derive(Debug, thiserror::Error)]
pub enum GatewayError {
    #[error("AI is switched off")]
    AiDisabled,
    #[error("this provider sends data off this computer and External AI is switched off")]
    ExternalDisabled,
    #[error("that provider is not set up or is disabled")]
    UnknownProvider,
    #[error("choose a model for this provider first")]
    NoModel,
    #[error(transparent)]
    Destination(#[from] DestinationError),
    #[error("the API key was entered for a different address; enter it again for this one")]
    KeyForOtherDestination,
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error("free-text questions are switched off; choose one of the built-in questions")]
    FreeTextDisabled,
    #[error("not sent: {}", .0.message())]
    Blocked(Reason),
    #[error("there are no hosts with readings to share")]
    NothingToShare,
    #[error("too many hosts or too much context for one request")]
    TooLarge,
    #[error("that prepared request has expired or was already used; prepare it again")]
    Expired,
    #[error("review the data and approve it before sending")]
    ApprovalRequired,
    #[error("too many requests; wait a moment")]
    RateLimited,
    #[error("today's token budget is used up")]
    Budget,
    #[error("another AI request is already running")]
    Busy,
    #[error("cancelled")]
    Cancelled,
    #[error("the provider's reply contained the API key, so it was discarded")]
    KeyEchoed,
    #[error(transparent)]
    Provider(#[from] ProviderError),
}

impl GatewayError {
    /// A fixed code for the audit log and the window. Never carries any content.
    pub fn code(&self) -> &'static str {
        match self {
            Self::AiDisabled => "ai_disabled",
            Self::ExternalDisabled => "external_disabled",
            Self::UnknownProvider => "unknown_provider",
            Self::NoModel => "no_model",
            Self::Destination(_) => "destination",
            Self::KeyForOtherDestination => "key_destination",
            Self::Secret(_) => "keychain",
            Self::FreeTextDisabled => "free_text_disabled",
            Self::Blocked(_) => "blocked_content",
            Self::NothingToShare => "nothing_to_share",
            Self::TooLarge => "too_large",
            Self::Expired => "expired",
            Self::ApprovalRequired => "approval_required",
            Self::RateLimited => "rate_limited",
            Self::Budget => "budget",
            Self::Busy => "busy",
            Self::Cancelled => "cancelled",
            Self::KeyEchoed => "key_echoed",
            Self::Provider(ProviderError::Auth) => "provider_auth",
            Self::Provider(ProviderError::Forbidden) => "provider_forbidden",
            Self::Provider(ProviderError::Redirect) => "provider_redirect",
            Self::Provider(ProviderError::Timeout) => "provider_timeout",
            Self::Provider(_) => "provider_error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    Summary,
    Declining,
    Storage,
    Priorities,
}

impl Preset {
    fn text(self) -> &'static str {
        match self {
            Self::Summary => "Summarise the health of this infrastructure.",
            Self::Declining => "Why might infrastructure health be declining?",
            Self::Storage => "Which hosts are under storage pressure?",
            Self::Priorities => "Which risks should be investigated first?",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Question {
    Preset(Preset),
    Text(String),
}

/// What the person is shown before anything leaves.
#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub id: Uuid,
    pub provider_id: Uuid,
    pub provider_name: String,
    pub model: String,
    /// The full address the request will be posted to.
    pub destination: String,
    pub external: bool,
    pub privacy_profile: PrivacyProfile,
    pub categories: Vec<&'static str>,
    /// Which saved host each reference stands for. For this window only; it is not part of the payload.
    pub references: Vec<(HostRef, Uuid)>,
    /// The request body, byte for byte.
    pub payload: String,
    pub sha256: String,
    pub bytes: usize,
    pub requires_approval: bool,
    pub tools_enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Answer {
    pub text: String,
    pub usage: Usage,
    pub duration_ms: u64,
}

struct Prepared {
    provider: Profile,
    url: String,
    body: String,
    hosts: u16,
    at: Instant,
    requires_approval: bool,
}

#[derive(Default)]
struct State {
    identities: IdentityMap,
    prepared: HashMap<Uuid, Prepared>,
    recent: VecDeque<Instant>,
    sending: bool,
}

pub struct Gateway {
    secrets: Arc<dyn SecretStore>,
    state: Mutex<State>,
    /// Raised to cancel whatever is in flight.
    epoch: watch::Sender<u64>,
}

/// Facts about a request, for the audit log.
#[derive(Debug, Clone)]
pub struct SentInfo {
    pub provider_id: Uuid,
    pub model: String,
    pub hosts: u16,
}

impl Gateway {
    pub fn new(secrets: Arc<dyn SecretStore>) -> Self {
        Self { secrets, state: Mutex::default(), epoch: watch::channel(0).0 }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Stop the request in flight.
    pub fn cancel(&self) {
        self.epoch.send_modify(|e| *e += 1);
    }

    /// AI switched off, settings changed or the vault locked: cancel, and forget what was prepared.
    pub fn revoke_prepared(&self) {
        self.cancel();
        self.state().prepared.clear();
    }

    /// As [`Self::revoke_prepared`], and forget the host references too.
    pub fn revoke_all(&self) {
        self.revoke_prepared();
        self.state().identities.clear();
    }

    pub fn set_key(&self, profile: &Profile, key: Zeroizing<String>) -> Result<(), GatewayError> {
        let origin = Destination::of(profile)?.origin().to_string();
        Ok(self.secrets.set(profile.id, &StoredKey { origin, key })?)
    }

    pub fn delete_key(&self, profile: Uuid) -> Result<(), GatewayError> {
        Ok(self.secrets.delete(profile)?)
    }

    /// Whether a key is saved for this profile and its current address. The key itself is never returned.
    pub fn has_key(&self, profile: &Profile) -> bool {
        matches!(self.key_for(profile), Ok(Some(_)))
    }

    fn key_for(&self, profile: &Profile) -> Result<Option<Zeroizing<String>>, GatewayError> {
        let destination = Destination::of(profile)?;
        match self.secrets.get(profile.id) {
            Ok(Some(k)) if k.origin == destination.origin() => Ok(Some(k.key)),
            Ok(Some(_)) => Err(GatewayError::KeyForOtherDestination),
            Ok(None) => Ok(None),
            // A local server usually needs no key, so a computer without a keychain can still use one.
            Err(_) if destination.loopback => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// The checks every request to a provider passes, including the ones that carry no infrastructure data.
    fn allowed(&self, settings: &Settings, profile_id: Uuid) -> Result<(Profile, Destination), GatewayError> {
        if !settings.ai_enabled {
            return Err(GatewayError::AiDisabled);
        }
        let profile = settings.profile(profile_id).filter(|p| p.enabled).ok_or(GatewayError::UnknownProvider)?;
        let destination = Destination::of(profile)?;
        if !stays_on_this_computer(profile, &destination) && !settings.external_ai_enabled {
            return Err(GatewayError::ExternalDisabled);
        }
        Ok((profile.clone(), destination))
    }

    fn rate(&self, per_minute: u32) -> Result<(), GatewayError> {
        let mut state = self.state();
        while state.recent.front().is_some_and(|t| t.elapsed() >= Duration::from_secs(60)) {
            state.recent.pop_front();
        }
        if state.recent.len() >= per_minute.clamp(1, 60) as usize {
            return Err(GatewayError::RateLimited);
        }
        state.recent.push_back(Instant::now());
        Ok(())
    }

    /// Ask the provider which models it has. Sends no data about any host.
    pub async fn list_models(&self, settings: &Settings, profile_id: Uuid) -> Result<Vec<String>, GatewayError> {
        let (profile, destination) = self.allowed(settings, profile_id)?;
        self.rate(settings.requests_per_minute)?;
        let key = self.key_for(&profile)?;
        let timeout = Duration::from_secs(u64::from(profile.timeout_secs.clamp(5, 600)));
        let mut cancelled = self.epoch.subscribe();
        let work = async {
            let client = providers::client(&destination, timeout)?;
            let request = providers::authorize(client.get(destination.models_url()), profile.api_mode, key.as_ref().map(|k| k.as_str()));
            let body = providers::read_json(providers::send(request).await?).await?;
            let mut models = providers::parse_models(profile.api_mode, &body)?;
            if let Some(k) = &key {
                models.retain(|m| !m.contains(k.as_str()));
            }
            Ok::<_, GatewayError>(models)
        };
        tokio::select! {
            r = work => r,
            _ = cancelled.changed() => Err(GatewayError::Cancelled),
        }
    }

    /// Validate, build and keep a request. Nothing is sent.
    ///
    /// `identities` are saved names, addresses and usernames, used only to refuse a question that mentions one.
    pub fn prepare(
        &self,
        settings: &Settings,
        profile_id: Uuid,
        hosts: &[(Uuid, HostFacts)],
        question: &Question,
        identities: &[String],
    ) -> Result<Preview, GatewayError> {
        let (profile, destination) = self.allowed(settings, profile_id)?;
        if profile.model.trim().is_empty() {
            return Err(GatewayError::NoModel);
        }
        let question = match question {
            Question::Preset(p) => p.text().to_string(),
            Question::Text(_) if !settings.allow_free_text => return Err(GatewayError::FreeTextDisabled),
            Question::Text(t) => {
                screen::scan_question(t, identities).map_err(GatewayError::Blocked)?;
                t.trim().to_string()
            }
        };
        if hosts.len() > MAX_HOSTS {
            return Err(GatewayError::TooLarge);
        }
        let assessed: Vec<_> = hosts.iter().map(|(id, f)| (*id, *f, assess(f))).filter(|(_, _, a)| a.status != crate::rules::HealthStatus::Unknown).collect();
        if assessed.is_empty() {
            return Err(GatewayError::NothingToShare);
        }
        let references: Vec<(HostRef, Uuid)> = {
            let mut state = self.state();
            assessed.iter().map(|(id, _, _)| (state.identities.reference(*id), *id)).collect()
        };
        let shared = settings.shared();
        let context = SafeContext::build(references.iter().zip(&assessed).map(|((r, _), (_, f, a))| (r.clone(), *f, a.clone())), &shared, settings.figures());
        let context = serde_json::to_string(&context).map_err(|_| GatewayError::TooLarge)?;
        screen::scan_payload(&context).map_err(GatewayError::Blocked)?;
        let user = format!("Summary:\n{context}\n\nQuestion:\n{question}");
        let body = providers::request_body(&profile, &Prompt { system: SYSTEM, user: &user });
        let body = serde_json::to_string_pretty(&body).map_err(|_| GatewayError::TooLarge)?;
        if body.len() > MAX_PAYLOAD {
            return Err(GatewayError::TooLarge);
        }
        // The key must be in a header only. If it is somehow in the body (typed into a model name), refuse.
        if self.key_for(&profile)?.is_some_and(|k| !k.is_empty() && body.contains(k.as_str())) {
            return Err(GatewayError::Blocked(Reason::Token));
        }
        let url = destination.completion_url(&profile.model, profile.streaming)?;

        let mut categories = vec!["host status"];
        for (on, name) in [(shared.cpu, "CPU"), (shared.memory, "memory"), (shared.disk, "disk"), (shared.load, "load"), (shared.containers, "container counts"), (shared.services, "service counts")] {
            if on && settings.figures() {
                categories.push(name);
            }
        }
        if shared.findings {
            categories.push("rule findings");
        }
        categories.push("your question");

        let external = !stays_on_this_computer(&profile, &destination);
        let requires_approval = settings.approve_every_request || (external && !profile.reviewed);
        let preview = Preview {
            id: Uuid::new_v4(),
            provider_id: profile.id,
            provider_name: profile.name.clone(),
            model: profile.model.clone(),
            destination: url.clone(),
            external,
            privacy_profile: settings.privacy_profile,
            categories,
            references,
            sha256: Sha256::digest(body.as_bytes()).iter().map(|b| format!("{b:02x}")).collect(),
            bytes: body.len(),
            payload: body.clone(),
            requires_approval,
            tools_enabled: false,
        };
        let mut state = self.state();
        state.prepared.retain(|_, p| p.at.elapsed() < PREPARED_TTL);
        while state.prepared.len() >= MAX_PREPARED {
            let Some(oldest) = state.prepared.iter().min_by_key(|(_, p)| p.at).map(|(id, _)| *id) else { break };
            state.prepared.remove(&oldest);
        }
        state.prepared.insert(preview.id, Prepared { provider: profile, url, body, hosts: preview.references.len() as u16, at: Instant::now(), requires_approval });
        Ok(preview)
    }

    /// Send a prepared request, once. `settings` are the current ones: what was allowed when it was prepared is checked
    /// again. `on_text` gets the answer as it arrives; the returned answer is the whole of it.
    pub async fn send(
        &self,
        settings: &Settings,
        id: Uuid,
        approved: bool,
        tokens_today: u64,
        on_text: &(dyn Fn(&str) + Send + Sync),
    ) -> (Option<SentInfo>, Result<Answer, GatewayError>) {
        // Subscribed before any check, so a cancel that arrives during them is not lost.
        let mut cancelled = self.epoch.subscribe();
        let prepared = {
            let mut state = self.state();
            match state.prepared.get(&id) {
                None => return (None, Err(GatewayError::Expired)),
                Some(p) if p.requires_approval && !approved => return (None, Err(GatewayError::ApprovalRequired)),
                Some(_) if state.sending => return (None, Err(GatewayError::Busy)),
                Some(_) => {}
            }
            state.sending = true;
            state.prepared.remove(&id)
        };
        let Some(prepared) = prepared else {
            self.state().sending = false;
            return (None, Err(GatewayError::Expired));
        };
        let info = SentInfo { provider_id: prepared.provider.id, model: prepared.provider.model.clone(), hosts: prepared.hosts };
        let work = self.transmit(settings, prepared, tokens_today, on_text);
        let result = tokio::select! {
            r = work => r,
            _ = cancelled.changed() => Err(GatewayError::Cancelled),
        };
        self.state().sending = false;
        (Some(info), result)
    }

    async fn transmit(&self, settings: &Settings, p: Prepared, tokens_today: u64, on_text: &(dyn Fn(&str) + Send + Sync)) -> Result<Answer, GatewayError> {
        if p.at.elapsed() >= PREPARED_TTL {
            return Err(GatewayError::Expired);
        }
        let (current, destination) = self.allowed(settings, p.provider.id)?;
        // The profile may have been edited since: the approval was for the old one.
        if (Profile { reviewed: false, ..current }) != (Profile { reviewed: false, ..p.provider.clone() }) {
            return Err(GatewayError::Expired);
        }
        if settings.daily_token_budget.is_some_and(|budget| tokens_today >= budget) {
            return Err(GatewayError::Budget);
        }
        self.rate(settings.requests_per_minute)?;
        let key = self.key_for(&p.provider)?;
        let secret: &str = key.as_ref().map_or("", |k| k.as_str());
        let started = Instant::now();
        let timeout = Duration::from_secs(u64::from(p.provider.timeout_secs.clamp(5, 600)));
        let client = providers::client(&destination, timeout)?;
        let request = client.post(&p.url).header("content-type", "application/json").body(p.body);
        let response = providers::send(providers::authorize(request, p.provider.api_mode, key.as_ref().map(|k| k.as_str()))).await?;

        // The last `key length` bytes are held back, so a key split across two pieces is caught before any of it shows.
        let (mut text, mut shown, mut echoed) = (String::new(), 0usize, false);
        let usage = providers::read_answer(p.provider.api_mode, response, &mut |piece| {
            text.push_str(piece);
            if !secret.is_empty() && text.contains(secret) {
                echoed = true;
                return Err(ProviderError::Invalid);
            }
            let mut safe = text.len().saturating_sub(secret.len());
            while !text.is_char_boundary(safe) {
                safe -= 1;
            }
            if safe > shown {
                on_text(&text[shown..safe]);
                shown = safe;
            }
            Ok(())
        })
        .await;
        if echoed {
            return Err(GatewayError::KeyEchoed);
        }
        let usage = usage?;
        if text.len() > shown {
            on_text(&text[shown..]);
        }
        Ok(Answer { text, usage, duration_ms: started.elapsed().as_millis() as u64 })
    }
}
