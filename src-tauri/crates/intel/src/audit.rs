//! A local record of what was asked, allowed and refused. It holds identifiers, enums and counts: never a question, an
//! answer, a payload, a URL, a key or a host.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

const FILE: &str = "audit.jsonl";
const MAX_ENTRIES: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    RequestPrepared,
    RequestSent,
    RequestBlocked,
    RequestFailed,
    ConnectionTested,
    ModelsListed,
    AiEnabled,
    AiDisabled,
    McpSessionRequested,
    McpSessionApproved,
    McpSessionRevoked,
    McpToolCall,
    McpRefused,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub at_ms: u64,
    pub event: Event,
    #[serde(default)]
    pub provider_id: Option<Uuid>,
    #[serde(default)]
    pub model: Option<String>,
    /// A short fixed code for why something was blocked or failed.
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub hosts: u16,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub input_tokens: Option<u64>,
    #[serde(default)]
    pub output_tokens: Option<u64>,
    #[serde(default)]
    pub session: Option<Uuid>,
    /// A name from the tool registry, never text a client sent.
    #[serde(default)]
    pub tool: Option<String>,
}

impl Entry {
    pub fn new(at_ms: u64, event: Event) -> Self {
        Self { at_ms, event, provider_id: None, model: None, reason: None, hosts: 0, duration_ms: 0, input_tokens: None, output_tokens: None, session: None, tool: None }
    }
}

pub struct AuditLog {
    dir: PathBuf,
    lock: Mutex<()>,
}

impl AuditLog {
    pub fn new(dir: &Path) -> Self {
        Self { dir: dir.to_path_buf(), lock: Mutex::new(()) }
    }

    /// Oldest first. Damaged lines are skipped.
    pub fn entries(&self) -> Vec<Entry> {
        std::fs::read_to_string(self.dir.join(FILE)).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }

    pub fn append(&self, entry: Entry, retention_days: u16) -> std::io::Result<()> {
        let _guard = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let cutoff = entry.at_ms.saturating_sub(u64::from(retention_days.max(1)) * 86_400_000);
        let mut all = self.entries();
        all.push(entry);
        all.retain(|e| e.at_ms >= cutoff);
        let skip = all.len().saturating_sub(MAX_ENTRIES);
        let mut out = String::new();
        for e in &all[skip..] {
            out.push_str(&serde_json::to_string(e)?);
            out.push('\n');
        }
        std::fs::create_dir_all(&self.dir)?;
        std::fs::write(self.dir.join(FILE), out)
    }

    pub fn clear(&self) -> std::io::Result<()> {
        let _guard = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        match std::fs::remove_file(self.dir.join(FILE)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Tokens the providers reported since `since_ms`.
    pub fn tokens_since(&self, since_ms: u64) -> u64 {
        self.entries().iter().filter(|e| e.at_ms >= since_ms).map(|e| e.input_tokens.unwrap_or(0) + e.output_tokens.unwrap_or(0)).sum()
    }
}
