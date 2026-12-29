//! Snapshots of host figures over time, and what changed between them. Pure: the application keeps the file (encrypted
//! with the vault key). A snapshot is the same numbers the rules use, so nothing a server wrote is stored.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::rules::{assess, HealthStatus, HostFacts, Reading, RuleId};

/// Per host, whatever the retention.
const MAX_POINTS: usize = 2000;
/// Two readings closer than this are one snapshot.
const MIN_GAP_MS: u64 = 60_000;
const DAY_MS: u64 = 86_400_000;
const HOUR_MS: u64 = 3_600_000;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub at_ms: u64,
    pub facts: HostFacts,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    Status { from: HealthStatus, to: HealthStatus },
    Appeared { rule: RuleId },
    Resolved { rule: RuleId },
    Containers { from: u32, to: u32 },
    Services { from: u32, to: u32 },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub host_id: Uuid,
    pub at_ms: u64,
    pub change: Change,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    hosts: HashMap<Uuid, Vec<Point>>,
}

impl History {
    pub fn push(&mut self, host: Uuid, at_ms: u64, facts: HostFacts, retention_days: u16) {
        // "Not collected" says nothing about the host.
        if facts.reading == Reading::NotCollected {
            return;
        }
        let points = self.hosts.entry(host).or_default();
        if points.last().is_some_and(|p| at_ms < p.at_ms + MIN_GAP_MS) {
            points.pop();
        }
        points.push(Point { at_ms, facts });
        self.prune(at_ms, retention_days);
    }

    pub fn prune(&mut self, now_ms: u64, retention_days: u16) {
        let cutoff = now_ms.saturating_sub(u64::from(retention_days.max(1)) * DAY_MS);
        for points in self.hosts.values_mut() {
            points.retain(|p| p.at_ms >= cutoff);
            let extra = points.len().saturating_sub(MAX_POINTS);
            points.drain(..extra);
        }
        self.hosts.retain(|_, p| !p.is_empty());
    }

    pub fn points(&self, host: Uuid) -> &[Point] {
        self.hosts.get(&host).map_or(&[], Vec::as_slice)
    }

    pub fn latest(&self) -> impl Iterator<Item = (Uuid, Point)> + '_ {
        self.hosts.iter().filter_map(|(id, p)| Some((*id, *p.last()?)))
    }

    /// The last snapshot at or before `at_ms`.
    pub fn at(&self, host: Uuid, at_ms: u64) -> Option<Point> {
        self.points(host).iter().rev().find(|p| p.at_ms <= at_ms).copied()
    }

    pub fn forget(&mut self, host: Uuid) {
        self.hosts.remove(&host);
    }

    /// How many percentage points the fullest disk grew over about the last day, ending now with `current`. `None`
    /// without a snapshot from between one and 36 hours ago.
    pub fn disk_growth(&self, host: Uuid, now_ms: u64, current: Option<f64>) -> Option<f64> {
        let current = current?;
        let from = self.points(host).iter().find(|p| p.facts.disk_pct.is_some() && p.at_ms + DAY_MS + DAY_MS / 2 >= now_ms && p.at_ms + HOUR_MS <= now_ms)?;
        Some(current - from.facts.disk_pct?)
    }

    /// What changed at or after `since_ms`, newest first. These are changes seen between two snapshots: the time is
    /// when it was noticed, and one change happening after another does not show that it caused it.
    pub fn events(&self, since_ms: u64) -> Vec<Event> {
        let mut out = Vec::new();
        for (&host_id, points) in &self.hosts {
            for pair in points.windows(2).filter(|w| w[1].at_ms >= since_ms) {
                out.extend(diff(&pair[0].facts, &pair[1].facts).into_iter().map(|change| Event { host_id, at_ms: pair[1].at_ms, change }));
            }
        }
        out.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then(a.host_id.cmp(&b.host_id)));
        out.truncate(500);
        out
    }
}

pub fn diff(a: &HostFacts, b: &HostFacts) -> Vec<Change> {
    let (x, y) = (assess(a), assess(b));
    let mut out = Vec::new();
    if x.status != y.status {
        out.push(Change::Status { from: x.status, to: y.status });
    }
    // Only a reading that worked can say a problem is gone.
    let has = |f: &[crate::rules::Finding], r: RuleId| f.iter().any(|v| v.rule == r);
    out.extend(y.findings.iter().filter(|f| !has(&x.findings, f.rule)).map(|f| Change::Appeared { rule: f.rule }));
    if b.reading == Reading::Ok {
        out.extend(x.findings.iter().filter(|f| !has(&y.findings, f.rule)).map(|f| Change::Resolved { rule: f.rule }));
    }
    if let (Some(p), Some(q)) = (a.containers, b.containers) {
        if p.running != q.running {
            out.push(Change::Containers { from: p.running, to: q.running });
        }
    }
    if let (Some(p), Some(q)) = (a.services, b.services) {
        if p.running != q.running {
            out.push(Change::Services { from: p.running, to: q.running });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(d: f64) -> HostFacts {
        HostFacts { reading: Reading::Ok, disk_pct: Some(d), ..Default::default() }
    }

    #[test]
    fn retention_growth_and_changes() {
        let (mut h, id) = (History::default(), Uuid::new_v4());
        let t = 100 * DAY_MS;
        h.push(id, t - 10 * DAY_MS, disk(10.0), 7);
        h.push(id, t - 20 * HOUR_MS, disk(70.0), 7);
        assert_eq!(h.points(id).len(), 1, "older than the retention");
        h.push(id, t, disk(91.0), 7);
        h.push(id, t + 1000, disk(92.0), 7);
        assert_eq!(h.points(id).len(), 2, "readings a second apart are one snapshot");
        assert_eq!(h.disk_growth(id, t + 1000, Some(92.0)), Some(22.0));
        assert_eq!(h.disk_growth(id, t - 20 * HOUR_MS, Some(70.0)), None, "nothing an hour earlier");
        let events: Vec<Change> = h.events(0).into_iter().map(|e| e.change).collect();
        assert!(events.contains(&Change::Status { from: HealthStatus::Healthy, to: HealthStatus::Critical }));
        assert!(events.contains(&Change::Appeared { rule: RuleId::DiskFull }));
        // A host that cannot be read has not had its problems resolved.
        let gone = diff(&disk(95.0), &HostFacts { reading: Reading::Unreachable, ..Default::default() });
        assert!(!gone.iter().any(|c| matches!(c, Change::Resolved { .. })), "{gone:?}");
        assert_eq!(h.at(id, t - HOUR_MS).unwrap().facts.disk_pct, Some(70.0));
    }
}
