//! The only types that may be put in front of a model. Every field is an enum, a bounded number or a random
//! [`HostRef`]. **Do not add a `String`, a map or a `serde_json::Value` here**: that is what would let a host name or a
//! line of server output through. `no_field_can_carry_free_text` in the gateway tests checks the serialised form.

use serde::Serialize;

use crate::identity::HostRef;
use crate::rules::{Assessment, Category, Counts, HealthStatus, HostFacts, RuleId, Severity};
use crate::settings::Shared;

pub const SCHEMA_VERSION: u8 = 1;
/// Hosts in one request.
pub const MAX_HOSTS: usize = 100;

#[derive(Debug, Clone, Serialize)]
pub struct SafeHost {
    pub host: HostRef,
    pub status: HealthStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_percent: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swap_percent: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fullest_disk_percent: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_per_cpu_percent: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub containers: Option<Counts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub services: Option<Counts>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SafeFinding {
    pub host: HostRef,
    pub rule: RuleId,
    pub category: Category,
    pub severity: Severity,
}

#[derive(Debug, Clone, Serialize)]
pub struct SafeContext {
    pub schema_version: u8,
    pub hosts: Vec<SafeHost>,
    pub findings: Vec<SafeFinding>,
}

fn bounded(c: Option<Counts>) -> Option<Counts> {
    let cap = |n: u32| n.min(10_000);
    c.map(|c| Counts { total: cap(c.total), running: cap(c.running), failing: cap(c.failing), restarting: cap(c.restarting) })
}

/// To the nearest 5, so a reading cannot be used to tell one machine from another by its exact figures.
fn coarse(v: Option<f64>) -> Option<u16> {
    v.filter(|v| v.is_finite()).map(|v| ((v.clamp(0.0, 1000.0) / 5.0).round() * 5.0) as u16)
}

impl SafeContext {
    /// The approved transformation from trusted facts. Categories the person does not share are left out entirely,
    /// values and findings alike.
    pub fn build(hosts: impl IntoIterator<Item = (HostRef, HostFacts, Assessment)>, shared: &Shared, figures: bool) -> Self {
        let mut out = SafeContext { schema_version: SCHEMA_VERSION, hosts: Vec::new(), findings: Vec::new() };
        for (host, f, a) in hosts.into_iter().take(MAX_HOSTS) {
            out.hosts.push(SafeHost {
                host: host.clone(),
                status: a.status,
                cpu_percent: coarse(f.cpu_pct).filter(|_| figures && shared.cpu),
                memory_percent: coarse(f.memory_pct).filter(|_| figures && shared.memory),
                swap_percent: coarse(f.swap_pct).filter(|_| figures && shared.memory),
                fullest_disk_percent: coarse(f.disk_pct).filter(|_| figures && shared.disk),
                load_per_cpu_percent: coarse(f.load_per_cpu_pct).filter(|_| figures && shared.load),
                containers: bounded(f.containers).filter(|_| figures && shared.containers),
                services: bounded(f.services).filter(|_| figures && shared.services),
            });
            out.findings.extend(a.findings.iter().filter(|x| shared.findings && shared.allows(x.category)).map(|x| SafeFinding {
                host: host.clone(),
                rule: x.rule,
                category: x.category,
                severity: x.severity,
            }));
        }
        out
    }
}
