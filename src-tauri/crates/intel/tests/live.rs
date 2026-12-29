//! Against a real model server or provider. Not run by default:
//!
//!     SSHVAULT_AI_URL=http://127.0.0.1:8080 SSHVAULT_AI_KIND=llama_cpp SSHVAULT_AI_MODE=openai_compatible \
//!       cargo test -p sshvault-intel --test live -- --ignored --nocapture
//!
//! `SSHVAULT_AI_KEY` and `SSHVAULT_AI_MODEL` are optional; without a model the first one offered is used. The request
//! holds one made-up host.

use std::sync::{Arc, Mutex};

use sshvault_intel::gateway::{Gateway, Preset, Question};
use sshvault_intel::rules::{HostFacts, Reading};
use sshvault_intel::secrets::{SecretError, SecretStore, StoredKey};
use sshvault_intel::settings::{Profile, Settings};
use uuid::Uuid;
use zeroize::Zeroizing;

struct EnvKey(Option<String>, String);
impl SecretStore for EnvKey {
    fn set(&self, _: Uuid, _: &StoredKey) -> Result<(), SecretError> {
        Ok(())
    }
    fn get(&self, _: Uuid) -> Result<Option<StoredKey>, SecretError> {
        Ok(self.0.as_ref().map(|k| StoredKey { origin: self.1.clone(), key: Zeroizing::new(k.clone()) }))
    }
    fn delete(&self, _: Uuid) -> Result<(), SecretError> {
        Ok(())
    }
}

#[tokio::test]
#[ignore = "needs a real model server; see the top of this file"]
async fn a_real_server_lists_its_models_and_answers() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let url = var("SSHVAULT_AI_URL").expect("SSHVAULT_AI_URL");
    let word = |n: &str, d: &str| serde_json::Value::String(var(n).unwrap_or_else(|| d.into()));
    let mut profile = Profile {
        id: Uuid::new_v4(),
        name: "live".into(),
        kind: serde_json::from_value(word("SSHVAULT_AI_KIND", "custom")).unwrap(),
        api_mode: serde_json::from_value(word("SSHVAULT_AI_MODE", "openai_compatible")).unwrap(),
        base_url: url,
        model: String::new(),
        timeout_secs: 120,
        max_response_tokens: 400,
        streaming: false,
        enabled: true,
        reviewed: false,
    };
    let origin = sshvault_intel::destination::Destination::of(&profile).unwrap().origin().to_string();
    let gateway = Gateway::new(Arc::new(EnvKey(var("SSHVAULT_AI_KEY"), origin)));
    let settings = |p: &Profile| Settings { ai_enabled: true, external_ai_enabled: true, providers: vec![p.clone()], requests_per_minute: 60, ..Default::default() };

    let models = gateway.list_models(&settings(&profile), profile.id).await.expect("model list");
    println!("{} models, first: {:?}", models.len(), models.first());
    profile.model = var("SSHVAULT_AI_MODEL").or(models.first().cloned()).expect("a model");

    let facts = vec![(Uuid::new_v4(), HostFacts { reading: Reading::Ok, cpu_pct: Some(20.0), memory_pct: Some(40.0), disk_pct: Some(96.0), ..Default::default() })];
    for streaming in [false, true] {
        profile.streaming = streaming;
        let s = settings(&profile);
        let preview = gateway.prepare(&s, profile.id, &facts, &Question::Preset(Preset::Priorities), &[]).unwrap();
        let pieces = Mutex::new(0);
        let (_, answer) = gateway.send(&s, preview.id, true, 0, &|_| *pieces.lock().unwrap() += 1).await;
        let answer = answer.expect("an answer");
        println!("streaming={streaming}: {} pieces, {:?}, {} ms\n{}\n", pieces.lock().unwrap(), answer.usage, answer.duration_ms, answer.text);
        assert!(!answer.text.trim().is_empty());
        assert!(answer.usage.output_tokens.is_some_and(|n| n > 0), "tokens are reported");
        assert!(!streaming || *pieces.lock().unwrap() > 1, "a streamed answer arrives in pieces");
    }
}
