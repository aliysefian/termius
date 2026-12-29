//! The application's side of infrastructure intelligence: the collector that reduces a host reading to numbers, the
//! keychain for provider keys, and what is kept while the vault is open. Everything that decides what may leave the
//! computer is in the `sshvault-intel` crate, which cannot see the rest of this application.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use sshvault_intel::mcp::Sessions;
use sshvault_intel::audit::AuditLog;
use sshvault_intel::gateway::Gateway;
use sshvault_intel::history::History;
use sshvault_intel::rules::{HostFacts, Reading};
use sshvault_intel::secrets::{SecretError, SecretStore, StoredKey};
use sshvault_intel::settings::Settings;
use uuid::Uuid;

use crate::crypto::{self, MasterKey};
use crate::hostmetrics::model::{Platform, Sample};

/// Whether this build has MCP access at all. Released builds do not: without the `mcp-preview` feature its switch reads
/// as off, and nothing in the window can turn it on.
pub const MCP_AVAILABLE: bool = cfg!(feature = "mcp-preview");

/// The settings as a build may use them. Without MCP access its switch is off, whatever the file or the window says.
pub fn permitted(mut settings: Settings, mcp: bool) -> Settings {
    settings.mcp_enabled &= mcp;
    settings
}

/// Apart from the vault's own keychain entries (`SSHVault`).
const SERVICE: &str = "SSHVault AI provider";

pub struct KeychainSecrets;

fn entry(profile: Uuid) -> Result<keyring::Entry, SecretError> {
    keyring::Entry::new(SERVICE, &profile.to_string()).map_err(|_| SecretError)
}

impl SecretStore for KeychainSecrets {
    fn set(&self, profile: Uuid, key: &StoredKey) -> Result<(), SecretError> {
        let json = zeroize::Zeroizing::new(serde_json::to_string(key).map_err(|_| SecretError)?);
        entry(profile)?.set_password(&json).map_err(|_| SecretError)
    }

    fn get(&self, profile: Uuid) -> Result<Option<StoredKey>, SecretError> {
        match entry(profile)?.get_password() {
            Ok(json) => serde_json::from_str(&zeroize::Zeroizing::new(json)).map(Some).map_err(|_| SecretError),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(SecretError),
        }
    }

    fn delete(&self, profile: Uuid) -> Result<(), SecretError> {
        match entry(profile)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(SecretError),
        }
    }
}

/// A full reading reduced to the numbers the rules use. Names, mounts, interfaces and notes are all left behind here.
pub fn facts(s: &Sample, age_secs: u64) -> HostFacts {
    if !matches!(s.platform, Platform::Linux) {
        return HostFacts { reading: Reading::Unsupported, age_secs, ..Default::default() };
    }
    HostFacts {
        reading: Reading::Ok,
        cpu_pct: s.cpu.as_ref().and_then(|c| c.total_pct),
        memory_pct: s.memory.as_ref().map(|m| m.used_pct),
        swap_pct: s.memory.as_ref().filter(|m| m.swap_total > 0).map(|m| m.swap_used as f64 * 100.0 / m.swap_total as f64),
        disk_pct: s.filesystems.iter().map(|f| f.used_pct).reduce(f64::max),
        load_per_cpu_pct: s.load.zip(s.cpu.as_ref()).filter(|(_, c)| c.logical > 0).map(|(l, c)| l.m1 * 100.0 / f64::from(c.logical)),
        iowait_pct: s.cpu.as_ref().and_then(|c| c.iowait_pct),
        cpu_temp_c: s.cpu_temperature(),
        age_secs,
        ..Default::default()
    }
}

fn history_aad(vault: Uuid) -> Vec<u8> {
    format!("sshvault.intelligence.history/{vault}").into_bytes()
}

/// One host's last collection, kept in memory until the vault locks.
#[derive(Clone)]
pub struct Collected {
    pub facts: HostFacts,
    pub at_ms: u64,
    /// Why it could not be read. Shown on this computer only.
    pub error: Option<String>,
}

pub struct Intelligence {
    dir: std::path::PathBuf,
    pub settings: Mutex<Settings>,
    pub gateway: Arc<Gateway>,
    pub audit: AuditLog,
    pub collected: Mutex<HashMap<Uuid, Collected>>,
    /// The open vault's snapshots, once read. Forgotten on lock.
    history: Mutex<Option<(Uuid, History)>>,
    /// External MCP clients: the open sessions, and the listener while MCP is on and the vault open.
    pub sessions: Mutex<Sessions>,
    pub mcp: Mutex<Option<crate::intel_mcp::Server>>,
}

impl Intelligence {
    pub fn new(config_dir: &Path) -> Self {
        Self::with_secrets(config_dir, Arc::new(KeychainSecrets))
    }

    pub fn with_secrets(config_dir: &Path, secrets: Arc<dyn SecretStore>) -> Self {
        let dir = config_dir.join("intelligence");
        Self { settings: Mutex::new(permitted(Settings::load(&dir), MCP_AVAILABLE)), gateway: Arc::new(Gateway::new(secrets)), audit: AuditLog::new(&dir), collected: Mutex::default(), history: Mutex::default(), sessions: Mutex::default(), mcp: Mutex::default(), dir }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn store(&self, settings: Settings) -> std::io::Result<()> {
        let settings = permitted(settings, MCP_AVAILABLE);
        let mut current = self.settings.lock().unwrap_or_else(|p| p.into_inner());
        settings.save(&self.dir)?;
        *current = settings;
        Ok(())
    }

    /// The vault locked: cancel any request and forget everything read from hosts and every reference.
    pub fn lock(&self) {
        self.stop_mcp();
        self.gateway.revoke_all();
        self.collected.lock().unwrap_or_else(|p| p.into_inner()).clear();
        *self.history.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }

    /// Stop listening, drop every connection and forget every approval.
    pub fn stop_mcp(&self) {
        *self.mcp.lock().unwrap_or_else(|p| p.into_inner()) = None;
        self.sessions.lock().unwrap_or_else(|p| p.into_inner()).revoke_all();
    }

    fn history_path(&self, vault: Uuid) -> std::path::PathBuf {
        self.dir.join(format!("history-{vault}.bin"))
    }

    /// Run `f` on the vault's snapshot history, reading it first if needed. A file that cannot be decrypted or parsed
    /// is an empty history. With `write`, the result is sealed with the vault key and saved.
    pub fn with_history<R>(&self, vault: Uuid, key: &MasterKey, write: bool, f: impl FnOnce(&mut History) -> R) -> std::io::Result<R> {
        let mut slot = self.history.lock().unwrap_or_else(|p| p.into_inner());
        if slot.as_ref().is_none_or(|(id, _)| *id != vault) {
            let loaded = std::fs::read(self.history_path(vault))
                .ok()
                .and_then(|b| crypto::decrypt(key, &b, &history_aad(vault)).ok())
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            *slot = Some((vault, loaded));
        }
        let (_, history) = slot.as_mut().expect("just filled");
        let out = f(history);
        if write {
            let sealed = crypto::encrypt(key, &serde_json::to_vec(history)?, &history_aad(vault)).map_err(|e| std::io::Error::other(e.to_string()))?;
            std::fs::create_dir_all(&self.dir)?;
            let tmp = self.history_path(vault).with_extension("tmp");
            std::fs::write(&tmp, sealed)?;
            std::fs::rename(tmp, self.history_path(vault))?;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hostmetrics::model::*;

    #[test]
    fn history_is_sealed_with_the_vault_key_and_forgotten_on_lock() {
        let dir = tempfile::tempdir().unwrap();
        let intel = Intelligence::new(dir.path());
        let (vault, key, host) = (Uuid::new_v4(), MasterKey::generate(), Uuid::new_v4());
        let facts = HostFacts { reading: Reading::Ok, disk_pct: Some(50.0), ..Default::default() };
        intel.with_history(vault, &key, true, |h| h.push(host, 1_000_000, facts, 7)).unwrap();
        let file = std::fs::read(dir.path().join(format!("intelligence/history-{vault}.bin"))).unwrap();
        assert!(!String::from_utf8_lossy(&file).contains(&host.to_string()));
        intel.lock();
        assert_eq!(intel.with_history(vault, &key, false, |h| h.points(host).len()).unwrap(), 1);
        intel.lock();
        assert_eq!(intel.with_history(vault, &MasterKey::generate(), false, |h| h.points(host).len()).unwrap(), 0);
    }

    /// On this computer's real keychain, with a made-up provider and key; the entry is removed again.
    #[test]
    #[ignore = "needs an unlocked system keychain"]
    fn a_provider_key_survives_the_real_keychain_and_can_be_removed() {
        let (store, id) = (KeychainSecrets, Uuid::new_v4());
        assert!(store.get(id).unwrap().is_none());
        store.set(id, &StoredKey { origin: "https://example.com".into(), key: zeroize::Zeroizing::new("made-up".into()) }).unwrap();
        let read = store.get(id).unwrap().unwrap();
        assert_eq!((read.origin.as_str(), read.key.as_str()), ("https://example.com", "made-up"));
        store.delete(id).unwrap();
        assert!(store.get(id).unwrap().is_none());
        store.delete(id).unwrap();
    }

    #[test]
    fn a_new_installation_has_ai_and_mcp_switched_off() {
        let dir = tempfile::tempdir().unwrap();
        let s = Intelligence::new(dir.path()).settings();
        assert!(!s.ai_enabled && !s.external_ai_enabled && !s.mcp_enabled && !s.allow_free_text && s.approve_every_request);
        assert!(s.providers.is_empty());
    }

    /// A settings file left by a preview build, or edited by hand, must not switch MCP on in a build without it.
    #[test]
    fn a_build_without_mcp_ignores_its_switch_in_the_file_and_never_saves_it() {
        let dir = tempfile::tempdir().unwrap();
        let on = Settings { ai_enabled: true, external_ai_enabled: true, mcp_enabled: true, ..Default::default() };
        on.save(&dir.path().join("intelligence")).unwrap();
        let intel = Intelligence::new(dir.path());
        let loaded = intel.settings();
        assert_eq!((loaded.ai_enabled, loaded.external_ai_enabled, loaded.mcp_enabled), (true, true, MCP_AVAILABLE));
        intel.store(on).unwrap();
        let saved = Settings::load(&dir.path().join("intelligence"));
        assert_eq!((saved.ai_enabled, saved.external_ai_enabled, saved.mcp_enabled), (true, true, MCP_AVAILABLE));
        assert_eq!(intel.settings().mcp_enabled, MCP_AVAILABLE);
    }

    /// Server-controlled strings in a reading must not survive into the facts, which have no place for them.
    #[test]
    fn facts_keep_numbers_only() {
        let canary = "CANARY-SERVER-TEXT";
        let sample = Sample {
            host_id: Uuid::new_v4(),
            taken_at_ms: 1,
            platform: Platform::Linux,
            baseline: Baseline::First,
            uptime_secs: Some(5.0),
            cpu: None,
            memory: None,
            load: None,
            processes: None,
            filesystems: vec![Filesystem { device: canary.into(), mount: canary.into(), fstype: Some(canary.into()), total: 10, used: 9, available: 1, used_pct: 90.0 }],
            disks: Vec::new(),
            network: None,
            temperatures: Vec::new(),
            gpus: Vec::new(),
            notes: vec![canary.into()],
            capabilities: Default::default(),
            info: StaticInfo { hostname: Some(canary.into()), ..Default::default() },
        };
        let f = facts(&sample, 3);
        assert_eq!((f.reading, f.disk_pct, f.age_secs), (Reading::Ok, Some(90.0), 3));
        assert!(!format!("{f:?}").contains(canary));
    }

    /// The whole path on this machine's own /proc: the real read-only script, the real parser, the rules, and the
    /// request that would be sent. The machine's name, address, user, mount points and interfaces must not be in it.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_real_reading_leaves_no_trace_of_this_machine_in_the_request() {
        use crate::hostmetrics::manager::{BoxFuture, HostExec, HostMetricsManager};
        use sshvault_intel::gateway::{Preset, Question};
        use sshvault_intel::settings::{ApiMode, PrivacyProfile, Profile, ProviderKind};

        struct Local;
        impl HostExec for Local {
            fn exec<'a>(&'a self, _: Uuid, script: &'a str, _: std::time::Duration) -> BoxFuture<'a, Result<String, String>> {
                Box::pin(async move {
                    let out = tokio::process::Command::new("sh").arg("-c").arg(script).output().await.map_err(|e| e.to_string())?;
                    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
                })
            }
        }
        struct NoKeys;
        impl SecretStore for NoKeys {
            fn set(&self, _: Uuid, _: &StoredKey) -> Result<(), SecretError> {
                Ok(())
            }
            fn get(&self, _: Uuid) -> Result<Option<StoredKey>, SecretError> {
                Ok(None)
            }
            fn delete(&self, _: Uuid) -> Result<(), SecretError> {
                Ok(())
            }
        }
        let host = Uuid::new_v4();
        let sample = HostMetricsManager::new(Arc::new(Local), Default::default(), None).sample(host, std::time::Duration::ZERO).await.expect("this machine");

        let profile = Profile { id: Uuid::new_v4(), name: "local".into(), kind: ProviderKind::Ollama, api_mode: ApiMode::OpenaiCompatible, base_url: "http://127.0.0.1:9".into(), model: "m".into(), timeout_secs: 5, max_response_tokens: 100, streaming: false, enabled: true, reviewed: false };
        let id = profile.id;
        let settings = Settings { ai_enabled: true, providers: vec![profile], privacy_profile: PrivacyProfile::InfrastructureHealth, ..Default::default() };
        let preview = Gateway::new(Arc::new(NoKeys)).prepare(&settings, id, &[(host, facts(&sample, 0))], &Question::Preset(Preset::Summary), &[]).expect("a preview");

        let mut private: Vec<String> = sample.filesystems.iter().flat_map(|f| [f.device.clone(), f.mount.clone()]).collect();
        private.extend(sample.info.hostname.clone());
        private.extend(sample.network.iter().flat_map(|n| n.interfaces.iter().map(|i| i.name.clone())));
        private.extend(std::env::var("USER").ok());
        private.push(host.to_string());
        // Very short names ("/", "lo") occur inside ordinary words and say nothing.
        for name in private.iter().filter(|n| n.len() > 3) {
            assert!(!preview.payload.contains(name.as_str()), "{name} is in the payload");
        }
        assert!(preview.payload.contains(preview.references[0].0.as_str()));
    }

}
