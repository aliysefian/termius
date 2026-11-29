// What to protect on a host, decided from what was found there. Deterministic and explainable: each recommendation
// says why, which places were found and which were not, and what the scanning account cannot read. A place that was
// not found is never invented; a service is judged by its programs and files, not by whether it is running.
import type { CategoryId, DetectionStatus, FimSeverity, HostEnvironment, Policy, PolicyPath, ProfileId } from "./model";
import { DEFAULT_LIMITS } from "./model";
import { evidenceOf } from "./probe";
import { PROFILES, TEMPLATES, type Template } from "./templates";

export type RecStatus = "recommended" | "already_protected" | "partially_protected" | "requires_permission" | "not_applicable" | "unable_to_verify";

export interface PathState {
  path: string;
  kind: "file" | "dir";
  /** `found`: it is there. `unreadable`: it is there (or its folder is) but this account cannot read it. */
  state: "found" | "missing" | "unreadable";
}

export interface Recommendation {
  templateId: string;
  templateVersion: number;
  category: CategoryId;
  name: string;
  why: string;
  status: RecStatus;
  /** What the host showed: the service is installed, the system is Linux, and so on. */
  evidence: DetectionStatus;
  paths: PathState[];
  /** What a policy made from this would watch: found or unreadable paths, never missing ones. */
  watch: PolicyPath[];
  severity: FimSeverity;
  intervalSecs: number;
  /** In the profile chosen. */
  included: boolean;
}

const dirOf = (p: string) => p.endsWith("/");
const clean = (p: string) => (p.length > 1 && p.endsWith("/") ? p.slice(0, -1) : p);

function toPolicyPath(path: string, kind: "file" | "dir", depth: number): PolicyPath {
  return { path: clean(path), kind, recursive: kind === "dir" && depth > 1, depth, include: [], exclude: [], custom: false };
}

export function pathsFor(t: Template, env: HostEnvironment): PathState[] {
  const out: PathState[] = [];
  for (const c of t.candidates) {
    const probe = env.paths[c];
    const kind = dirOf(c) ? "dir" : "file";
    if (!probe || probe.kind === "unknown") out.push({ path: clean(c), kind, state: "missing" });
    else if (probe.kind === "none") out.push({ path: clean(c), kind, state: "missing" });
    else if (probe.kind === "denied" || !probe.readable) out.push({ path: clean(c), kind, state: "unreadable" });
    else out.push({ path: clean(c), kind: probe.kind === "dir" ? "dir" : "file", state: "found" });
  }
  // Configs that move: what looking inside the folders found.
  for (const d of t.discover) for (const p of env.found[`${t.id}#${d.dir}`] ?? []) out.push({ path: p, kind: "file", state: "found" });
  return out;
}

export function recommend(env: HostEnvironment, profile: ProfileId, policies: Policy[], coverage: (templateId: string) => "protected" | "partial" | "none" = () => "none", chosen?: CategoryId[]): Recommendation[] {
  const prof = PROFILES.find((p) => p.id === profile) ?? PROFILES[1];
  const include = new Set<CategoryId>(chosen ?? prof.categories);
  return TEMPLATES.map((t): Recommendation => {
    const evidence: DetectionStatus = t.platforms.includes(env.kernel) ? evidenceOf(env, t.evidence) : env.kernel ? "unsupported" : "unknown";
    const paths = evidence === "detected" || evidence === "permission_denied" ? pathsFor(t, env) : [];
    const watch = paths.filter((p) => p.state !== "missing").map((p) => toPolicyPath(p.path, p.kind, p.kind === "dir" ? t.depth : 1));
    const readable = paths.filter((p) => p.state === "found").length;
    const blocked = paths.filter((p) => p.state === "unreadable").length;
    const have = coverage(t.id);
    let status: RecStatus;
    if (evidence === "unsupported" || evidence === "not_detected") status = "not_applicable";
    else if (evidence === "unknown") status = "unable_to_verify";
    else if (have === "protected") status = "already_protected";
    else if (have === "partial") status = "partially_protected";
    else if (watch.length === 0) status = evidence === "permission_denied" ? "requires_permission" : "not_applicable";
    else if (readable === 0 && blocked > 0) status = "requires_permission";
    else status = "recommended";
    return {
      templateId: t.id,
      templateVersion: t.version,
      category: t.category,
      name: t.name,
      why: t.why,
      status,
      evidence,
      paths,
      watch,
      severity: t.severity,
      intervalSecs: t.intervalSecs,
      included: include.has(t.category),
    };
  });
}

/** A policy from a recommendation, with the template's id and version kept and nothing yet approved. */
export function policyFrom(rec: Recommendation, hostId: string, serverId: string | undefined, id: string, now: number): Policy {
  const t = TEMPLATES.find((x) => x.id === rec.templateId)!;
  return {
    id,
    hostId,
    ...(serverId ? { serverId } : {}),
    name: rec.name,
    category: rec.category,
    templateId: rec.templateId,
    templateVersion: rec.templateVersion,
    customized: false,
    severity: rec.severity,
    intervalSecs: rec.intervalSecs,
    checks: { ...t.checks },
    paths: rec.watch.map((p) => ({ ...p })),
    limits: { ...DEFAULT_LIMITS },
    enabled: true,
    createdAt: now,
  };
}

/** The numbers on the review screen, counted from what was found and nothing else. */
export function summarize(recs: Recommendation[]) {
  const chosen = recs.filter((r) => r.included && (r.status === "recommended" || r.status === "requires_permission" || r.status === "partially_protected"));
  const paths = chosen.flatMap((r) => r.paths.filter((p) => p.state !== "missing"));
  return {
    categories: chosen.length,
    detected: paths.length,
    accessible: paths.filter((p) => p.state === "found").length,
    needPermission: paths.filter((p) => p.state === "unreadable").length,
  };
}
