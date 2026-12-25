//! Deterministic health analysis. No model is involved: the same figures always give the same findings and score.

use serde::{Deserialize, Serialize};

/// Whether the figures could be read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reading {
    Ok,
    /// The host did not answer, or the collection failed.
    Unreachable,
    /// A system there is no collector for.
    Unsupported,
    #[default]
    NotCollected,
}

/// How many containers or services there are and how they are doing. `failing` is unhealthy containers, failed units.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub total: u32,
    pub running: u32,
    pub failing: u32,
    pub restarting: u32,
}

/// What the application knows about a host, **numbers only**. Nothing a server can put text into has a place here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HostFacts {
    pub reading: Reading,
    pub cpu_pct: Option<f64>,
    pub memory_pct: Option<f64>,
    pub swap_pct: Option<f64>,
    /// The fullest filesystem.
    pub disk_pct: Option<f64>,
    /// One-minute load divided by the number of CPUs, as a percentage.
    pub load_per_cpu_pct: Option<f64>,
    pub iowait_pct: Option<f64>,
    pub cpu_temp_c: Option<f64>,
    pub containers: Option<Counts>,
    pub services: Option<Counts>,
    /// Percentage points the fullest disk grew over about a day, from the snapshot history.
    pub disk_growth_pct: Option<f64>,
    /// How long ago the figures were taken.
    pub age_secs: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    Healthy,
    Warning,
    Critical,
    Offline,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Warning,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Cpu,
    Memory,
    Disk,
    Load,
    Temperature,
    Containers,
    Services,
    Availability,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleId {
    HostUnreachable,
    CpuHigh,
    MemoryHigh,
    SwapHigh,
    DiskFull,
    LoadHigh,
    IoWaitHigh,
    CpuHot,
    ContainerUnhealthy,
    ContainerRestarting,
    ServiceFailed,
    ServiceRestarting,
    DiskGrowing,
}

impl RuleId {
    pub fn category(self) -> Category {
        match self {
            Self::HostUnreachable => Category::Availability,
            Self::CpuHigh => Category::Cpu,
            Self::MemoryHigh | Self::SwapHigh => Category::Memory,
            Self::DiskFull | Self::DiskGrowing => Category::Disk,
            Self::LoadHigh | Self::IoWaitHigh => Category::Load,
            Self::CpuHot => Category::Temperature,
            Self::ContainerUnhealthy | Self::ContainerRestarting => Category::Containers,
            Self::ServiceFailed | Self::ServiceRestarting => Category::Services,
        }
    }

    /// What a person can look at next. Shown on this computer; never written by a model.
    pub fn investigation(self) -> &'static str {
        match self {
            Self::HostUnreachable => "Check that the host is powered on and reachable, then try connecting in a terminal.",
            Self::CpuHigh => "Open the host's process list and sort by CPU.",
            Self::MemoryHigh => "Open the host's process list and sort by memory.",
            Self::SwapHigh => "Check whether memory pressure is ongoing or left over from an earlier peak.",
            Self::DiskFull => "Find what grew on the fullest filesystem before it runs out.",
            Self::LoadHigh => "Compare load with CPU and disk activity to see what the queue is waiting on.",
            Self::IoWaitHigh => "Check disk activity and the health of the storage device.",
            Self::CpuHot => "Check cooling, fan speed and sustained CPU load.",
            Self::ContainerUnhealthy => "Open Containers for this host and read the failing health check.",
            Self::ContainerRestarting => "Read the restarting container's logs for why it exits.",
            Self::ServiceFailed => "Open Ops, Services for this host and read the failed unit's journal.",
            Self::ServiceRestarting => "Read the journal of the unit that keeps restarting.",
            Self::DiskGrowing => "Compare the fullest filesystem with yesterday: find what is writing.",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Finding {
    pub rule: RuleId,
    pub category: Category,
    pub severity: Severity,
    pub observed: Option<f64>,
    pub threshold: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Assessment {
    pub status: HealthStatus,
    /// 100 less 30 for each critical and 10 for each warning finding. `None` when nothing was measured.
    pub score: Option<u8>,
    pub findings: Vec<Finding>,
}

/// (rule, value, warning at, critical at)
type Check = (RuleId, Option<f64>, f64, Option<f64>);

pub fn assess(f: &HostFacts) -> Assessment {
    match f.reading {
        Reading::Unreachable => {
            let finding = Finding { rule: RuleId::HostUnreachable, category: Category::Availability, severity: Severity::Critical, observed: None, threshold: None };
            return Assessment { status: HealthStatus::Offline, score: Some(0), findings: vec![finding] };
        }
        Reading::Unsupported | Reading::NotCollected => return Assessment { status: HealthStatus::Unknown, score: None, findings: Vec::new() },
        Reading::Ok => {}
    }
    let n = |v: Option<Counts>, pick: fn(Counts) -> u32| v.map(|c| f64::from(pick(c)));
    let checks: [Check; 12] = [
        (RuleId::CpuHigh, f.cpu_pct, 90.0, Some(98.0)),
        (RuleId::MemoryHigh, f.memory_pct, 85.0, Some(95.0)),
        (RuleId::SwapHigh, f.swap_pct, 50.0, None),
        (RuleId::DiskFull, f.disk_pct, 80.0, Some(90.0)),
        (RuleId::LoadHigh, f.load_per_cpu_pct, 150.0, Some(300.0)),
        (RuleId::IoWaitHigh, f.iowait_pct, 20.0, None),
        (RuleId::CpuHot, f.cpu_temp_c, 85.0, Some(95.0)),
        (RuleId::ContainerUnhealthy, n(f.containers, |c| c.failing), 1.0, None),
        (RuleId::ContainerRestarting, n(f.containers, |c| c.restarting), 1.0, None),
        (RuleId::ServiceFailed, n(f.services, |c| c.failing), 1.0, Some(5.0)),
        (RuleId::ServiceRestarting, n(f.services, |c| c.restarting), 1.0, None),
        (RuleId::DiskGrowing, f.disk_growth_pct, 5.0, None),
    ];
    let measured = checks.iter().any(|c| c.1.is_some_and(f64::is_finite));
    let findings: Vec<Finding> = checks
        .iter()
        .filter_map(|&(rule, value, warn, crit)| {
            let v = value.filter(|v| v.is_finite() && *v >= warn)?;
            let (severity, threshold) = match crit {
                Some(c) if v >= c => (Severity::Critical, c),
                _ => (Severity::Warning, warn),
            };
            Some(Finding { rule, category: rule.category(), severity, observed: Some(v), threshold: Some(threshold) })
        })
        .collect();
    let status = match findings.iter().map(|x| x.severity).max() {
        Some(Severity::Critical) => HealthStatus::Critical,
        Some(Severity::Warning) => HealthStatus::Warning,
        None if measured => HealthStatus::Healthy,
        None => HealthStatus::Unknown,
    };
    let penalty: u32 = findings.iter().map(|x| if x.severity == Severity::Critical { 30 } else { 10 }).sum();
    let score = measured.then(|| 100u32.saturating_sub(penalty) as u8);
    Assessment { status, score, findings }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok() -> HostFacts {
        HostFacts { reading: Reading::Ok, cpu_pct: Some(10.0), memory_pct: Some(40.0), disk_pct: Some(50.0), ..Default::default() }
    }

    #[test]
    fn thresholds_scores_and_unknowns() {
        let a = assess(&ok());
        assert_eq!((a.status, a.score), (HealthStatus::Healthy, Some(100)));
        let a = assess(&HostFacts { disk_pct: Some(91.0), memory_pct: Some(85.0), ..ok() });
        assert_eq!((a.status, a.score, a.findings.len()), (HealthStatus::Critical, Some(60), 2));
        assert_eq!(assess(&HostFacts { reading: Reading::Unreachable, ..ok() }).status, HealthStatus::Offline);
        assert_eq!(assess(&HostFacts::default()).score, None);
        // Nothing measured is not "healthy", and a broken number is not a finding.
        assert_eq!(assess(&HostFacts { reading: Reading::Ok, ..Default::default() }).status, HealthStatus::Unknown);
        assert_eq!(assess(&HostFacts { cpu_pct: Some(f64::NAN), ..ok() }).findings, vec![]);
    }
}
