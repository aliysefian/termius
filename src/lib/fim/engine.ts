// State changes of the File Integrity page as pure functions: take the saved state, return the next one. The page's
// store only calls these and saves the result, so what counts as approved, changed or covered is all tested here
// and never depends on a screen. Nothing in this file touches a host.
import { candidateFrom, compare } from "./compare";
import { applyFindings } from "./events";
import { KEEP_BASELINES, type BaselineSet, type Entry, type FimEvent, type FimState, type Policy, type ScanSummary } from "./model";
import type { ScanOutput } from "./scan";

const set = (s: FimState, id: string): BaselineSet => s.baselines[id] ?? { approved: null, candidate: null, history: [] };

export function upsertPolicy(s: FimState, p: Policy): FimState {
  const i = s.policies.findIndex((x) => x.id === p.id);
  const policies = i >= 0 ? s.policies.map((x) => (x.id === p.id ? p : x)) : [...s.policies, p];
  return { ...s, policies };
}

/** Removing a policy stops watching; its events stay as the record of what it saw. */
export function removePolicy(s: FimState, id: string): FimState {
  const { [id]: _b, ...baselines } = s.baselines;
  const { [id]: _s, ...scans } = s.scans;
  const { [id]: _l, ...last } = s.last;
  const { [id]: _v, ...verified } = s.verified;
  return { ...s, policies: s.policies.filter((p) => p.id !== id), baselines, scans, last, verified };
}

const nextVersion = (b: BaselineSet) => Math.max(0, b.approved?.version ?? 0, b.candidate?.version ?? 0, ...b.history.map((h) => h.version)) + 1;

/** An initial (or later) scan becomes a candidate for review. It is never compared against and never approved here. */
export function captureCandidate(s: FimState, policyId: string, out: ScanOutput, hostId: string, now: number): FimState {
  const b = set(s, policyId);
  return { ...s, baselines: { ...s.baselines, [policyId]: { ...b, candidate: candidateFrom(out, nextVersion(b), hostId, now) } } };
}

export function discardCandidate(s: FimState, policyId: string): FimState {
  return { ...s, baselines: { ...s.baselines, [policyId]: { ...set(s, policyId), candidate: null } } };
}

/**
 * The person accepts the candidate. The baseline it replaces is kept in the history, and events already recorded stay.
 * Paths that differed from the old baseline are by this act accepted as they now are.
 */
export function approveCandidate(s: FimState, policyId: string, now: number): FimState {
  const b = set(s, policyId);
  if (!b.candidate) return s;
  const approved = { ...b.candidate, approvedAt: now };
  const history = (b.approved ? [b.approved, ...b.history] : b.history).slice(0, KEEP_BASELINES);
  const verified = Object.fromEntries(Object.keys(approved.entries).map((p) => [p, now]));
  return {
    ...s,
    baselines: { ...s.baselines, [policyId]: { approved, candidate: null, history } },
    verified: { ...s.verified, [policyId]: verified },
    last: { ...s.last, [policyId]: { ...approved.entries } },
  };
}

export type ScanResult = { ok: true; out: ScanOutput } | { ok: false; error: string };

export interface Ingested {
  state: FimState;
  /** Events this scan created: the only ones that are announced. */
  created: FimEvent[];
  summary: ScanSummary;
}

/** Fold a scan into the state. A scan that failed or did not finish records that and nothing else. */
export function ingestScan(s: FimState, policy: Policy, result: ScanResult, now: number, newId: () => string): Ingested {
  const prev = s.scans[policy.id];
  const base = set(s, policy.id).approved;
  const fail = (note: string): Ingested => {
    const summary: ScanSummary = { at: now, hostId: policy.hostId, status: "failed", note, inspected: 0, unavailable: 0, lastCompleteAt: prev?.lastCompleteAt ?? null };
    return { state: { ...s, scans: { ...s.scans, [policy.id]: summary } }, created: [], summary };
  };
  if (!result.ok) return fail(result.error);
  if (!result.out.ended) return fail("the scan did not finish (it timed out or the connection dropped), so nothing was compared");
  if (!base) return fail("there is no approved baseline to compare with");

  const c = compare(base, policy, result.out);
  const unavailable = Object.keys(c.unavailable).length + result.out.truncated.size;
  const status = unavailable > 0 ? "partial" : "ok";
  const inspected = result.out.observed.filter((o) => o.state === "ok" || o.state === "nohash" || o.state === "missing").length;
  const reasons = [...new Set([...Object.values(c.unavailable), ...[...result.out.truncated].map(() => "a folder has more files than the limit")])];
  const summary: ScanSummary = {
    at: now,
    hostId: policy.hostId,
    status,
    note: unavailable > 0 ? `${unavailable} path${unavailable === 1 ? "" : "s"} could not be fully checked: ${reasons.slice(0, 2).join("; ")}` : "",
    inspected,
    unavailable,
    lastCompleteAt: status === "ok" ? now : (prev?.lastCompleteAt ?? null),
  };
  const verified = { ...(s.verified[policy.id] ?? {}) };
  for (const p of c.unchanged) verified[p] = now;
  const last: Record<string, Entry> = { ...(s.last[policy.id] ?? {}) };
  for (const o of result.out.observed) if (o.state === "ok" || o.state === "nohash") last[o.entry.path] = o.entry;
  const applied = applyFindings(s.events, policy, c.findings, verified, now, newId);
  return {
    state: { ...s, events: applied.events, scans: { ...s.scans, [policy.id]: summary }, last: { ...s.last, [policy.id]: last }, verified: { ...s.verified, [policy.id]: verified } },
    created: applied.created,
    summary,
  };
}

/** Policies that are due: enabled, with an approved baseline, not scanned within their interval (a restart finds them overdue). */
export function due(s: FimState, now: number, running: ReadonlySet<string>): Policy[] {
  return s.policies.filter((p) => p.enabled && !running.has(p.id) && !!s.baselines[p.id]?.approved && now - (s.scans[p.id]?.at ?? 0) >= p.intervalSecs * 1000);
}

/** Where each path stands against the approved baseline, from the last scan: for the host view. */
export type PathStatus = "unchanged" | "changed" | "unavailable" | "unknown";
export function pathStatuses(s: FimState, policy: Policy): Record<string, PathStatus> {
  const base = s.baselines[policy.id]?.approved;
  const out: Record<string, PathStatus> = {};
  if (!base) return out;
  const open = s.events.filter((e) => e.policyId === policy.id && e.state !== "resolved");
  for (const p of Object.keys(base.entries)) {
    const last = s.last[policy.id]?.[p];
    out[p] = !last ? "unknown" : open.some((e) => e.path === p) ? "changed" : p in base.gaps ? "unavailable" : "unchanged";
  }
  for (const e of open) if (!(e.path in out)) out[e.path] = "changed";
  return out;
}
