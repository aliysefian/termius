// What a scan's findings become: events that last. One exact state of one path is one event however many scans see
// it, a different state is a new event, and nothing here changes what was accepted: acknowledging or resolving an
// event leaves the baseline alone, and approving a new baseline is a separate, explicit act.
import type { Entry, FimEvent, FimSeverity, Finding, Policy } from "./model";
import { KEEP_EVENTS } from "./model";

const sig = (e: Entry | null) => (e ? [e.type, e.sha256 ?? "", e.size ?? "", e.mode ?? "", e.uid ?? "", e.gid ?? "", e.target ?? ""].join(":") : "gone");

/** Identifies this exact state of this path (what changed, and what it is now). */
export const fingerprint = (f: Finding) => `${[...f.kinds].sort().join("+")}|${sig(f.after)}`;

export interface Applied {
  events: FimEvent[];
  /** Only the ones this scan created; these are what are announced. */
  created: FimEvent[];
}

export function applyFindings(events: FimEvent[], policy: Pick<Policy, "id" | "hostId" | "serverId" | "severity">, findings: Finding[], lastVerified: Record<string, number>, now: number, newId: () => string): Applied {
  const next = [...events];
  const created: FimEvent[] = [];
  for (const f of findings) {
    const fp = fingerprint(f);
    const i = next.findIndex((e) => e.policyId === policy.id && e.path === f.path && e.fingerprint === fp);
    if (i >= 0) {
      // The same state again: counted, not announced. A resolved event stays resolved.
      next[i] = { ...next[i], lastSeenAt: now, seen: next[i].seen + 1 };
      continue;
    }
    const ev: FimEvent = {
      id: newId(),
      policyId: policy.id,
      hostId: policy.hostId,
      ...(policy.serverId ? { serverId: policy.serverId } : {}),
      path: f.path,
      kinds: f.kinds,
      severity: policy.severity,
      before: f.before,
      after: f.after,
      fingerprint: fp,
      firstDetectedAt: now,
      lastSeenAt: now,
      lastUnchangedAt: lastVerified[f.path] ?? null,
      seen: 1,
      state: "open",
      ackAt: null,
      resolvedAt: null,
    };
    next.unshift(ev);
    created.push(ev);
  }
  return { events: next.slice(0, KEEP_EVENTS), created };
}

/** Seen: stop calling it open. The baseline is not touched. */
export function acknowledge(events: FimEvent[], id: string, now: number): FimEvent[] {
  return events.map((e) => (e.id === id && e.state === "open" ? { ...e, state: "acknowledged", ackAt: now } : e));
}

/** Dealt with: it leaves the open list and stays in the history. The baseline is not touched. */
export function resolve(events: FimEvent[], id: string, now: number): FimEvent[] {
  return events.map((e) => (e.id === id && e.state !== "resolved" ? { ...e, state: "resolved", resolvedAt: now, ackAt: e.ackAt ?? now } : e));
}

export const isOpen = (e: FimEvent) => e.state !== "resolved";

export const SEVERITY_RANK: Record<FimSeverity, number> = { critical: 0, high: 1, medium: 2, low: 3 };

const KIND_TEXT: Record<string, string> = {
  content: "content changed",
  size: "size changed",
  permissions: "permissions changed",
  ownership: "owner changed",
  created: "created",
  deleted: "deleted",
  type: "type changed",
  symlink: "link target changed",
};
export const kindText = (k: string) => KIND_TEXT[k] ?? k;
