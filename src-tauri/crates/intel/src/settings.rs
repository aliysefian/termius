//! AI and intelligence settings, kept in a local file that is not part of the vault and is never synced. No secret is
//! stored here: provider keys live in the system keychain. A missing or damaged file means the defaults, and the
//! defaults have AI switched off.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::rules::Category;

const FILE: &str = "settings.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Openai,
    Anthropic,
    Gemini,
    Sub2api,
    Openrouter,
    Deepseek,
    Groq,
    Mistral,
    Ollama,
    LmStudio,
    Vllm,
    LlamaCpp,
    Litellm,
    Custom,
}

impl ProviderKind {
    /// A program that runs models itself. Gateways are not: they may pass a request on to anyone.
    pub fn runs_models(self) -> bool {
        matches!(self, Self::Ollama | Self::LmStudio | Self::Vllm | Self::LlamaCpp)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiMode {
    OpenaiCompatible,
    Anthropic,
    Gemini,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: Uuid,
    pub name: String,
    pub kind: ProviderKind,
    pub api_mode: ApiMode,
    pub base_url: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u32,
    #[serde(default = "default_max_tokens")]
    pub max_response_tokens: u32,
    #[serde(default = "yes")]
    pub streaming: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// The person has looked at a payload for this destination and sent it. Cleared when the destination changes.
    #[serde(default)]
    pub reviewed: bool,
}

fn default_timeout() -> u32 {
    90
}
fn default_max_tokens() -> u32 {
    1500
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivacyProfile {
    /// Host status and which rules fired. No figures.
    #[default]
    Strict,
    /// Status, findings and rounded CPU, memory, disk and load figures.
    InfrastructureHealth,
    /// The person chooses among the same categories.
    Custom,
}

/// The categories that may be shared. There is deliberately no switch for anything else: names, addresses, logs,
/// files, environment variables and credentials have no field in the contract to switch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    pub cpu: bool,
    pub memory: bool,
    pub disk: bool,
    pub load: bool,
    #[serde(default)]
    pub containers: bool,
    #[serde(default)]
    pub services: bool,
    pub findings: bool,
}

impl Shared {
    pub fn allows(&self, c: Category) -> bool {
        match c {
            Category::Cpu | Category::Temperature => self.cpu,
            Category::Memory => self.memory,
            Category::Disk => self.disk,
            Category::Load => self.load,
            Category::Containers => self.containers,
            Category::Services => self.services,
            Category::Availability => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub ai_enabled: bool,
    pub external_ai_enabled: bool,
    pub intelligence_enabled: bool,
    pub providers: Vec<Profile>,
    pub default_provider: Option<Uuid>,
    pub privacy_profile: PrivacyProfile,
    pub custom_shared: Shared,
    /// Off: only the built-in questions can be sent.
    pub allow_free_text: bool,
    pub approve_every_request: bool,
    pub requests_per_minute: u32,
    pub daily_token_budget: Option<u64>,
    pub audit_retention_days: u16,
    /// Keep a snapshot of each check, encrypted, on this computer.
    pub history_enabled: bool,
    pub history_retention_days: u16,
    /// Minutes between checks of the monitored hosts while the app is open and unlocked; 0 is off.
    pub monitor_interval_minutes: u32,
    pub monitored_hosts: Vec<Uuid>,
    /// Let an external MCP client on this computer ask. Each session still needs approval.
    pub mcp_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ai_enabled: false,
            mcp_enabled: false,
            external_ai_enabled: false,
            intelligence_enabled: true,
            providers: Vec::new(),
            default_provider: None,
            privacy_profile: PrivacyProfile::Strict,
            custom_shared: Shared { cpu: false, memory: false, disk: false, load: false, containers: false, services: false, findings: true },
            allow_free_text: false,
            approve_every_request: true,
            requests_per_minute: 6,
            daily_token_budget: None,
            audit_retention_days: 30,
            history_enabled: true,
            history_retention_days: 7,
            monitor_interval_minutes: 0,
            monitored_hosts: Vec::new(),
        }
    }
}

impl Settings {
    /// Which categories may appear at all. See [`Settings::figures`] for whether their values go with them.
    pub fn shared(&self) -> Shared {
        match self.privacy_profile {
            PrivacyProfile::Custom => self.custom_shared,
            PrivacyProfile::Strict | PrivacyProfile::InfrastructureHealth => Shared { cpu: true, memory: true, disk: true, load: true, containers: true, services: true, findings: true },
        }
    }

    pub fn profile(&self, id: Uuid) -> Option<&Profile> {
        self.providers.iter().find(|p| p.id == id)
    }

    /// Strict shares which rules fired but no figures.
    pub fn figures(&self) -> bool {
        self.privacy_profile != PrivacyProfile::Strict
    }

    pub fn load(dir: &Path) -> Settings {
        std::fs::read(path(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path(dir))
    }
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}
