//! Random references that stand in for hosts in anything sent to a model. The table lives in memory only and is
//! cleared when the vault locks or AI is switched off, so a reference cannot be followed from one session to the next.

use std::collections::HashMap;

use rand::Rng;
use serde::Serialize;
use uuid::Uuid;

/// `host_` and eight random hex digits. It can only be made here.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct HostRef(String);

impl HostRef {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Default)]
pub struct IdentityMap {
    by_host: HashMap<Uuid, HostRef>,
}

impl IdentityMap {
    pub fn reference(&mut self, host: Uuid) -> HostRef {
        if let Some(r) = self.by_host.get(&host) {
            return r.clone();
        }
        let r = loop {
            let candidate = HostRef(format!("host_{:08x}", rand::thread_rng().gen::<u32>()));
            if !self.by_host.values().any(|v| *v == candidate) {
                break candidate;
            }
        };
        self.by_host.insert(host, r.clone());
        r
    }

    pub fn clear(&mut self) {
        self.by_host.clear();
    }
}
