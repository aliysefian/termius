// Types and pure logic for the Intelligence page. The window holds no secrets here: a provider key goes to the backend
// once and never comes back, and host names are put back into answers only for display.

export type ProviderKind = "openai" | "anthropic" | "gemini" | "sub2api" | "openrouter" | "deepseek" | "groq" | "mistral" | "ollama" | "lm_studio" | "vllm" | "llama_cpp" | "litellm" | "custom";
export type ApiMode = "openai_compatible" | "anthropic" | "gemini";
export type PrivacyProfile = "strict" | "infrastructure_health" | "custom";
export type Preset = "summary" | "declining" | "storage" | "priorities";
export type Question = { kind: "preset"; value: Preset } | { kind: "text"; value: string };

export interface Profile {
  id: string;
  name: string;
  kind: ProviderKind;
  api_mode: ApiMode;
  base_url: string;
  model: string;
  timeout_secs: number;
  max_response_tokens: number;
  streaming: boolean;
  enabled: boolean;
  reviewed: boolean;
}

export type SharedKey = "cpu" | "memory" | "disk" | "load" | "containers" | "services" | "findings";

export interface Counts {
  total: number;
  running: number;
  failing: number;
  restarting: number;
}

export interface Settings {
  ai_enabled: boolean;
  external_ai_enabled: boolean;
  intelligence_enabled: boolean;
  providers: Profile[];
  default_provider: string | null;
  privacy_profile: PrivacyProfile;
  custom_shared: Record<SharedKey, boolean>;
  allow_free_text: boolean;
  approve_every_request: boolean;
  requests_per_minute: number;
  daily_token_budget: number | null;
  audit_retention_days: number;
  history_enabled: boolean;
  history_retention_days: number;
  monitor_interval_minutes: number;
  monitored_hosts: string[];
  mcp_enabled: boolean;
}

export type McpPermission = "hosts:discover" | "health:read" | "metrics:read" | "containers:read" | "services:read" | "topology:read" | "snapshots:read";

export const MCP_PERMISSIONS: { id: McpPermission; label: string }[] = [
  { id: "hosts:discover", label: "List the chosen hosts (as random references)" },
  { id: "health:read", label: "Health status and rule findings" },
  { id: "metrics:read", label: "CPU, memory, disk and load figures" },
  { id: "containers:read", label: "Container counts" },
  { id: "services:read", label: "Service counts" },
  { id: "topology:read", label: "Which hosts are reached through which" },
  { id: "snapshots:read", label: "Saved history (also needs health status)" },
];

export interface McpSession {
  id: string;
  name: string;
  program: string;
  created_at_ms: number;
  approved: boolean;
  permissions: McpPermission[];
  hosts: string[];
  expires_at_ms: number | null;
}

export interface McpStatus {
  available: boolean;
  listening: boolean;
  error: string | null;
  command: string;
  sessions: McpSession[];
}

/** What to paste into a client's MCP configuration. It holds no token or other secret: approval happens in the app. */
export function mcpConfig(command: string): string {
  return JSON.stringify({ mcpServers: { sshvault: { command, args: ["mcp"] } } }, null, 2);
}

export interface SettingsView {
  /** False in a build without MCP access: no MCP control is shown. */
  mcp_available: boolean;
  settings: Settings;
  has_key: Record<string, boolean>;
}

export type HealthStatus = "healthy" | "warning" | "critical" | "offline" | "unknown";

export interface HostReport {
  host_id: string;
  collected_at_ms: number;
  facts: { cpu: number | null; memory: number | null; disk: number | null; containers: Counts | null; services: Counts | null };
  assessment: { status: HealthStatus; score: number | null; findings: { rule: string; severity: "warning" | "critical"; observed: number | null; threshold: number | null }[] };
  investigations: string[];
  error: string | null;
}

export type Change =
  | { kind: "status"; from: HealthStatus; to: HealthStatus }
  | { kind: "appeared" | "resolved"; rule: string }
  | { kind: "containers" | "services"; from: number; to: number };

export interface Timeline {
  events: { host_id: string; at_ms: number; change: Change }[];
  snapshots: number;
}

export interface Snapshot {
  at_ms: number;
  facts: { reading: string; cpu_pct: number | null; memory_pct: number | null; disk_pct: number | null; load_per_cpu_pct: number | null; containers: Counts | null; services: Counts | null };
}

export interface Comparison {
  then: Snapshot | null;
  now: Snapshot | null;
}

export const RULES: Record<string, string> = {
  host_unreachable: "Could not be read",
  cpu_high: "High CPU",
  memory_high: "High memory",
  swap_high: "Swap in use",
  disk_full: "Disk filling up",
  disk_growing: "Disk growing fast",
  load_high: "High load",
  io_wait_high: "Waiting on disk",
  cpu_hot: "CPU running hot",
  container_unhealthy: "Unhealthy containers",
  container_restarting: "Containers restarting",
  service_failed: "Failed services",
  service_restarting: "Services restarting",
};

export function describeChange(c: Change): string {
  switch (c.kind) {
    case "status":
      return `Health changed from ${c.from} to ${c.to}`;
    case "appeared":
      return `New: ${RULES[c.rule] ?? c.rule}`;
    case "resolved":
      return `Cleared: ${RULES[c.rule] ?? c.rule}`;
    case "containers":
      return `Running containers ${c.from} → ${c.to}`;
    case "services":
      return `Running services ${c.from} → ${c.to}`;
  }
}

/** The figures of two snapshots side by side. A missing figure is shown as unknown, never as zero. */
export function compareRows(c: Comparison): { label: string; then: string; now: string }[] {
  const pct = (v: number | null | undefined) => (v === null || v === undefined ? "–" : `${Math.round(v)}%`);
  const count = (v: Counts | null | undefined) => (v ? `${v.running}/${v.total}, ${v.failing} failing` : "–");
  const a = c.then?.facts;
  const b = c.now?.facts;
  return [
    { label: "CPU", then: pct(a?.cpu_pct), now: pct(b?.cpu_pct) },
    { label: "Memory", then: pct(a?.memory_pct), now: pct(b?.memory_pct) },
    { label: "Fullest disk", then: pct(a?.disk_pct), now: pct(b?.disk_pct) },
    { label: "Load per CPU", then: pct(a?.load_per_cpu_pct), now: pct(b?.load_per_cpu_pct) },
    { label: "Containers", then: count(a?.containers), now: count(b?.containers) },
    { label: "Services", then: count(a?.services), now: count(b?.services) },
  ];
}

export interface Preview {
  id: string;
  provider_id: string;
  provider_name: string;
  model: string;
  destination: string;
  external: boolean;
  privacy_profile: PrivacyProfile;
  categories: string[];
  references: [string, string][];
  payload: string;
  sha256: string;
  bytes: number;
  requires_approval: boolean;
  tools_enabled: boolean;
}

export interface Answer {
  text: string;
  usage: { input_tokens: number | null; output_tokens: number | null };
  duration_ms: number;
}

export interface AuditEntry {
  at_ms: number;
  event: string;
  provider_id: string | null;
  model: string | null;
  reason: string | null;
  hosts: number;
  duration_ms: number;
  input_tokens: number | null;
  output_tokens: number | null;
  tool?: string | null;
}

/** Starting points for the provider form. Addresses can be changed; model names are never built in. */
export const PROVIDERS: { kind: ProviderKind; label: string; mode: ApiMode; url: string }[] = [
  { kind: "sub2api", label: "Sub2API (self-hosted)", mode: "openai_compatible", url: "" },
  { kind: "openai", label: "OpenAI", mode: "openai_compatible", url: "https://api.openai.com" },
  { kind: "anthropic", label: "Anthropic", mode: "anthropic", url: "https://api.anthropic.com" },
  { kind: "gemini", label: "Google Gemini", mode: "gemini", url: "https://generativelanguage.googleapis.com" },
  { kind: "openrouter", label: "OpenRouter", mode: "openai_compatible", url: "https://openrouter.ai/api/v1" },
  { kind: "deepseek", label: "DeepSeek", mode: "openai_compatible", url: "https://api.deepseek.com" },
  { kind: "groq", label: "Groq", mode: "openai_compatible", url: "https://api.groq.com/openai/v1" },
  { kind: "mistral", label: "Mistral", mode: "openai_compatible", url: "https://api.mistral.ai" },
  { kind: "ollama", label: "Ollama", mode: "openai_compatible", url: "http://127.0.0.1:11434" },
  { kind: "lm_studio", label: "LM Studio", mode: "openai_compatible", url: "http://127.0.0.1:1234" },
  { kind: "vllm", label: "vLLM", mode: "openai_compatible", url: "http://127.0.0.1:8000" },
  { kind: "llama_cpp", label: "llama.cpp server", mode: "openai_compatible", url: "http://127.0.0.1:8080" },
  { kind: "litellm", label: "LiteLLM", mode: "openai_compatible", url: "http://127.0.0.1:4000" },
  { kind: "custom", label: "Custom (OpenAI-compatible)", mode: "openai_compatible", url: "" },
];

export const PRESETS: { value: Preset; label: string }[] = [
  { value: "summary", label: "Summarise infrastructure health" },
  { value: "declining", label: "Why might health be declining?" },
  { value: "storage", label: "Which hosts are under storage pressure?" },
  { value: "priorities", label: "Which risks should I investigate first?" },
];

/** What can never be shared. These are not switches: the data contract has no field that could hold them. */
export const ALWAYS_BLOCKED = ["SSH passwords, keys and passphrases", "Vault contents and master password", "API keys and tokens", "Environment variables", "Logs, terminal history and command output", "Files and clipboard", "Database contents and credentials", "IP addresses, host names and user names", "File paths"];

/**
 * The host references in an answer replaced by the names saved on this computer. The result is plain text: it is never
 * treated as HTML or Markdown, and never sent back.
 */
export function resolveRefs(text: string, references: [string, string][], label: (hostId: string) => string | undefined): string {
  const names = new Map(references.map(([ref, id]) => [ref, label(id)]));
  return text.replace(/\bhost_[0-9a-f]{8}\b/g, (ref) => names.get(ref) ?? ref);
}

/** Requests sent and the tokens providers reported, per provider. Entries without a count add nothing. */
export function usage(entries: AuditEntry[]): { provider_id: string; requests: number; failed: number; input: number; output: number }[] {
  const by = new Map<string, { provider_id: string; requests: number; failed: number; input: number; output: number }>();
  for (const e of entries) {
    if (!e.provider_id || (e.event !== "request_sent" && e.event !== "request_failed")) continue;
    const row = by.get(e.provider_id) ?? { provider_id: e.provider_id, requests: 0, failed: 0, input: 0, output: 0 };
    row.requests += 1;
    if (e.event === "request_failed") row.failed += 1;
    row.input += e.input_tokens ?? 0;
    row.output += e.output_tokens ?? 0;
    by.set(e.provider_id, row);
  }
  return [...by.values()];
}

/** Hosts worst first: offline, critical, warning, unknown, healthy. */
export function byUrgency(reports: HostReport[]): HostReport[] {
  const rank: Record<HealthStatus, number> = { offline: 0, critical: 1, warning: 2, unknown: 3, healthy: 4 };
  return [...reports].sort((a, b) => rank[a.assessment.status] - rank[b.assessment.status] || (a.assessment.score ?? 101) - (b.assessment.score ?? 101));
}
