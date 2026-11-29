// Comparing a scan with what was accepted. Only the approved baseline is ever compared against, and only what was
// actually inspected counts: a path that could not be read is reported as unavailable, never as unchanged and never as
// changed. A scan that ended early (or a folder listing that was cut short) cannot show that anything was deleted.
import type { Baseline, Checks, Entry, Finding, ChangeKind, Observed, Policy } from "./model";
import type { ScanOutput } from "./scan";

export interface Comparison {
  findings: Finding[];
  /** Paths that matched their baseline on every attribute that could be checked. */
  unchanged: string[];
  /** Paths that could not be inspected, with why. Neither unchanged nor changed. */
  unavailable: Record<string, string>;
}

export function diffEntry(before: Entry, after: Entry, checks: Checks): ChangeKind[] {
  const kinds: ChangeKind[] = [];
  if (before.type !== after.type) return ["type"];
  if (after.type === "symlink") {
    if (before.target !== after.target) kinds.push("symlink");
  } else if (after.type === "file") {
    if (checks.hash && before.sha256 && after.sha256 && before.sha256 !== after.sha256) kinds.push("content");
    if (checks.size && before.size !== null && after.size !== null && before.size !== after.size) kinds.push("size");
  }
  if (checks.mode && before.mode !== null && after.mode !== null && before.mode !== after.mode) kinds.push("permissions");
  if (checks.owner && ((before.uid !== null && after.uid !== null && before.uid !== after.uid) || (before.gid !== null && after.gid !== null && before.gid !== after.gid))) kinds.push("ownership");
  return kinds;
}

/** The folder of a policy that a path is listed under, if any. */
function folderOf(path: string, policy: Pick<Policy, "paths">): string | null {
  return policy.paths.find((p) => p.kind === "dir" && path.startsWith(p.path.endsWith("/") ? p.path : `${p.path}/`))?.path ?? null;
}

export function compare(baseline: Baseline, policy: Pick<Policy, "paths" | "checks">, scan: ScanOutput): Comparison {
  const seen = new Map<string, Observed>();
  for (const o of scan.observed) seen.set(o.state === "ok" || o.state === "nohash" ? o.entry.path : o.path, o);
  const out: Comparison = { findings: [], unchanged: [], unavailable: {} };

  for (const [path, before] of Object.entries(baseline.entries)) {
    const o = seen.get(path);
    if (!o) {
      // Not in the output. For a file inside a folder that was listed completely, that is gone; otherwise it is unseen.
      const dir = folderOf(path, policy);
      if (scan.ended && dir && scan.complete.has(dir)) out.findings.push({ path, kinds: ["deleted"], before, after: null });
      else out.unavailable[path] = scan.ended ? "the folder's listing was cut short" : "the scan did not finish";
      continue;
    }
    if (o.state === "missing") out.findings.push({ path, kinds: ["deleted"], before, after: null });
    else if (o.state === "unavailable") out.unavailable[path] = o.why;
    else {
      const kinds = diffEntry(before, o.entry, policy.checks);
      if (o.state === "nohash") {
        // Everything but the content was compared; the content could not be, and that is said.
        if (before.sha256) out.unavailable[path] = o.why;
      }
      if (kinds.length) out.findings.push({ path, kinds, before, after: o.entry });
      else if (!(o.state === "nohash" && before.sha256)) out.unchanged.push(path);
    }
  }
  // What the baseline did not have: new files, and a listed file that was absent when the baseline was taken.
  for (const [path, o] of seen) {
    if ((o.state === "ok" || o.state === "nohash") && !(path in baseline.entries)) {
      // The folder itself or a single listed file that is new both count; a gap recorded at baseline time is not "created".
      if (path in baseline.gaps) continue;
      out.findings.push({ path, kinds: ["created"], before: null, after: o.entry });
    }
  }
  return out;
}

/** A baseline candidate from a scan: what was seen, and what could not be, so the person reviews both. */
export function candidateFrom(scan: ScanOutput, version: number, hostId: string, now: number): Baseline {
  const entries: Record<string, Entry> = {};
  const gaps: Record<string, string> = {};
  for (const o of scan.observed) {
    if (o.state === "ok") entries[o.entry.path] = o.entry;
    else if (o.state === "nohash") {
      entries[o.entry.path] = o.entry;
      gaps[o.entry.path] = o.why;
    } else if (o.state === "unavailable") gaps[o.path] = o.why;
  }
  for (const d of scan.truncated) gaps[d] = "the folder has more files than the limit, so only the first were listed";
  return { version, capturedAt: now, hostId, approvedAt: null, entries, gaps };
}
