// How well a category is covered on a host. "Protected" is earned: an approved baseline, a recent scan that reached
// every path, and nothing it could not read. It says the watched files are as they were accepted, and nothing more:
// this is not a security score and says nothing about the rest of the server.
import type { BaselineSet, CategoryId, DetectionStatus, FimState, HostEnvironment, Policy, ScanSummary } from "./model";
import { evidenceOf } from "./probe";
import { TEMPLATES } from "./templates";

export type CoverageStatus = "protected" | "partial" | "not_enabled" | "requires_permission" | "not_applicable" | "unknown";

export interface Coverage {
  category: CategoryId;
  status: CoverageStatus;
  /** One line saying why, for the person. */
  detail: string;
}

/** A scan is current while it is younger than this many intervals (plus a minute of slack). */
export const FRESH_INTERVALS = 3;
export const isFresh = (scan: ScanSummary | undefined, intervalSecs: number, now: number) => !!scan && scan.status !== "failed" && now - scan.at <= (FRESH_INTERVALS * intervalSecs + 60) * 1000;

export function policyCoverage(p: Policy, set: BaselineSet | undefined, scan: ScanSummary | undefined, now: number): { status: CoverageStatus; detail: string } {
  if (!p.enabled) return { status: "not_enabled", detail: "paused" };
  if (!set?.approved) return { status: "not_enabled", detail: set?.candidate ? "the baseline is waiting for your approval" : "no baseline yet" };
  if (!scan) return { status: "unknown", detail: "not scanned yet" };
  if (scan.status === "failed") return { status: "unknown", detail: scan.note || "the last scan failed" };
  if (!isFresh(scan, p.intervalSecs, now)) return { status: "unknown", detail: "the last scan is out of date" };
  const gaps = Object.keys(set.approved.gaps).length + scan.unavailable;
  if (gaps === 0 && scan.status === "ok") return { status: "protected", detail: "scanned and matching the approved baseline" };
  const total = Math.max(1, scan.inspected + scan.unavailable);
  if (scan.unavailable >= total) return { status: "requires_permission", detail: "this account cannot read the watched paths" };
  return { status: "partial", detail: scan.note || `${gaps} path${gaps === 1 ? "" : "s"} could not be fully checked` };
}

const RANK: Record<CoverageStatus, number> = { protected: 0, partial: 1, requires_permission: 2, unknown: 3, not_enabled: 4, not_applicable: 5 };

export function categoryCoverage(state: FimState, hostId: string, now: number): Coverage[] {
  const env: HostEnvironment | undefined = state.envs[hostId];
  const cats = [...new Set(TEMPLATES.map((t) => t.category))];
  return cats.map((category): Coverage => {
    const mine = state.policies.filter((p) => p.hostId === hostId && p.category === category);
    if (mine.length === 0) {
      if (!env) return { category, status: "unknown", detail: "this host has not been checked yet" };
      const evid: DetectionStatus[] = TEMPLATES.filter((t) => t.category === category).map((t) => evidenceOf(env, t.evidence));
      if (evid.every((e) => e === "not_detected" || e === "unsupported")) return { category, status: "not_applicable", detail: env.os.status === "unsupported" ? "this system is not supported yet" : "not found on this host" };
      if (evid.every((e) => e === "unknown")) return { category, status: "unknown", detail: "could not be checked" };
      return { category, status: "not_enabled", detail: "no protection set up" };
    }
    const parts = mine.map((p) => policyCoverage(p, state.baselines[p.id], state.scans[p.id], now));
    // The weakest policy decides: a category is protected only when every policy in it is.
    const worst = parts.reduce((a, b) => (RANK[b.status] > RANK[a.status] ? b : a));
    return { category, status: worst.status, detail: worst.detail };
  });
}
