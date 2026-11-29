// File Integrity: what is watched, what was accepted, and what was found. All plain data, so it saves as JSON and the
// logic around it (recommend, compare, events, coverage) is pure and tested. No file content is ever held: a file is
// its digest and its metadata.

export type FimSeverity = "critical" | "high" | "medium" | "low";
export const SEVERITIES: FimSeverity[] = ["critical", "high", "medium", "low"];

/** Why a capability is or is not known. `not_detected` is not `not_installed`: it only says nothing was found. */
export type DetectionStatus = "detected" | "not_detected" | "unsupported" | "permission_denied" | "unknown";

/** `custom` is a path the person added; it has no template and no coverage row. */
export type CategoryId = "account" | "ssh" | "admin" | "services" | "cron" | "web" | "database" | "container" | "custom";
export type ProfileId = "essential" | "recommended" | "advanced";

/** The attributes a policy compares. Creation and deletion are always noticed. */
export interface Checks {
  hash: boolean;
  size: boolean;
  mode: boolean;
  owner: boolean;
}
export const ALL_CHECKS: Checks = { hash: true, size: true, mode: true, owner: true };

export type EntryType = "file" | "dir" | "symlink" | "other";

/** One path as a scan saw it. */
export interface Entry {
  path: string;
  type: EntryType;
  size: number | null;
  /** Octal permissions such as `644`. */
  mode: string | null;
  uid: number | null;
  gid: number | null;
  mtime: number | null;
  /** SHA-256 of the content, computed on the host. `null` when it could not be (no permission, no tool, too large). */
  sha256: string | null;
  /** What a symbolic link points to; the link is never followed. */
  target: string | null;
}

/** What a scan could say about a path. Only `ok` and `missing` are answers; the rest say it could not be inspected. */
export type Observed =
  | { state: "ok"; entry: Entry }
  /** The host says there is nothing there. */
  | { state: "missing"; path: string }
  /** Metadata was read but the content could not be hashed, so a content change cannot be ruled out. */
  | { state: "nohash"; entry: Entry; why: string }
  /** It could not be inspected at all (permission, a timeout, an error). Neither unchanged nor changed. */
  | { state: "unavailable"; path: string; why: string };

export interface PolicyPath {
  path: string;
  kind: "file" | "dir";
  /** Look inside folders below this one (a folder's own files are always looked at). */
  recursive: boolean;
  /** How deep below a folder to look; 1 is its own files. */
  depth: number;
  include: string[];
  exclude: string[];
  /** Added by the person rather than found from a template. */
  custom: boolean;
}

export interface Limits {
  maxFiles: number;
  maxDepth: number;
  /** Larger files are listed but not hashed. */
  maxFileMb: number;
  maxSeconds: number;
}
export const DEFAULT_LIMITS: Limits = { maxFiles: 500, maxDepth: 3, maxFileMb: 64, maxSeconds: 60 };
export const HARD_LIMITS: Limits = { maxFiles: 5000, maxDepth: 8, maxFileMb: 1024, maxSeconds: 120 };

export interface Policy {
  id: string;
  /** The saved connection that scans: a connection profile, never "the server". Nothing switches it. */
  hostId: string;
  /** The server it belongs to when the connection is grouped (display only). */
  serverId?: string;
  name: string;
  category: CategoryId;
  templateId?: string;
  templateVersion?: number;
  /** The person changed what the template proposed. */
  customized: boolean;
  severity: FimSeverity;
  intervalSecs: number;
  checks: Checks;
  paths: PolicyPath[];
  limits: Limits;
  enabled: boolean;
  createdAt: number;
}

/** What a policy accepted as normal, at a moment, keyed by path. */
export interface Baseline {
  version: number;
  capturedAt: number;
  /** Who looked: the connection used, so an account with less access is not taken for one with more. */
  hostId: string;
  approvedAt: number | null;
  entries: Record<string, Entry>;
  /** Paths that were listed but could not be fully read when this was taken. */
  gaps: Record<string, string>;
}

export interface BaselineSet {
  /** What is compared against; null until one is approved. */
  approved: Baseline | null;
  /** Waiting for a person's review. Never compared against. */
  candidate: Baseline | null;
  /** Earlier approved baselines, newest first. */
  history: Baseline[];
}

export type ChangeKind = "content" | "size" | "permissions" | "ownership" | "created" | "deleted" | "type" | "symlink";

export interface Finding {
  path: string;
  kinds: ChangeKind[];
  before: Entry | null;
  after: Entry | null;
}

/** The result of one scan: what was seen, and what could not be. */
export interface ScanSummary {
  at: number;
  hostId: string;
  status: "ok" | "partial" | "failed";
  /** For `partial` or `failed`: why, in a sentence. */
  note: string;
  /** How many paths were inspected, and how many could not be. */
  inspected: number;
  unavailable: number;
  /** The last time every path of this policy was inspected successfully. */
  lastCompleteAt: number | null;
}

export type EventState = "open" | "acknowledged" | "resolved";

export interface FimEvent {
  id: string;
  policyId: string;
  hostId: string;
  serverId?: string;
  path: string;
  kinds: ChangeKind[];
  severity: FimSeverity;
  before: Entry | null;
  after: Entry | null;
  /** Identifies this exact state of the path, so the same unchanged state is one event however often it is scanned. */
  fingerprint: string;
  /** Detected by this scan; the change happened sometime after `lastUnchangedAt`. Polling cannot say when. */
  firstDetectedAt: number;
  lastSeenAt: number;
  lastUnchangedAt: number | null;
  seen: number;
  state: EventState;
  ackAt: number | null;
  resolvedAt: number | null;
}

/** What was learned about a host's environment by the read-only probe. */
export interface HostEnvironment {
  at: number;
  hostId: string;
  /** `linux` for the supported system; anything else is unsupported for now. */
  kernel: string;
  os: { status: DetectionStatus; id: string; version: string; pretty: string };
  init: string;
  /** Who the scan runs as: `null` when the probe did not say. Root is never assumed. */
  uid: number | null;
  user: string;
  hashTool: string | null;
  bins: Record<string, DetectionStatus>;
  paths: Record<string, PathProbe>;
  /** Paths found by looking inside a folder (a database's own config location). */
  found: Record<string, string[]>;
}

export interface PathProbe {
  kind: "file" | "dir" | "none" | "denied" | "other" | "unknown";
  readable: boolean;
}

export interface FimState {
  v: 1;
  policies: Policy[];
  baselines: Record<string, BaselineSet>;
  scans: Record<string, ScanSummary>;
  /** The last observation of each path of each policy: what "unchanged" and "changed since" are drawn from. */
  last: Record<string, Record<string, Entry>>;
  /** When each path last matched its approved baseline, per policy. */
  verified: Record<string, Record<string, number>>;
  events: FimEvent[];
  envs: Record<string, HostEnvironment>;
}

export const emptyState = (): FimState => ({ v: 1, policies: [], baselines: {}, scans: {}, last: {}, verified: {}, events: [], envs: {} });

/** The oldest events and baselines past these are dropped, so the saved document stays small. */
export const KEEP_EVENTS = 1000;
export const KEEP_BASELINES = 10;
