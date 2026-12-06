// Pure helpers for Local Services: new definitions, the same checks the backend makes, and words for each state.
import type { ForwardRule, LocalServiceDef, ServiceRuntime, ServiceType } from "./types";

export const TYPE_TEXT: Record<ServiceType, string> = {
  http_file_server: "HTTP File Server",
  webhook_receiver: "Webhook Receiver",
};

export const TYPE_HINT: Record<ServiceType, string> = {
  http_file_server: "Share a folder for download, read-only. For test files, configs and artifacts.",
  webhook_receiver: "Receive HTTP requests and inspect them. For debugging webhooks and callbacks.",
};

export function emptyDef(type: ServiceType): LocalServiceDef {
  const common = { bind_address: "127.0.0.1", port: 0, expire_minutes: 30 as number | null };
  return type === "http_file_server"
    ? { ...common, type, name: "File share", directory: "", listing: true, allow_hidden: false }
    : { ...common, type, name: "Webhook receiver", path: "/webhook", capture_body: false, max_body_kb: 64, response_status: 200, response_body: '{"received": true}', history: 100 };
}

export function isLoopback(addr: string): boolean {
  const a = addr.trim().replace(/^\[|\]$/g, "").toLowerCase();
  return a === "localhost" || a === "::1" || /^127(\.\d{1,3}){3}$/.test(a);
}

/** The same rules the backend applies; it has the last word. Returns field -> message. */
export function validateDef(d: LocalServiceDef): Record<string, string> {
  const e: Record<string, string> = {};
  if (!d.name.trim() || d.name.trim().length > 80) e.name = "Give the service a name of up to 80 characters.";
  if (!isLoopback(d.bind_address)) e.bind_address = "A service can only listen on this computer (127.0.0.1, ::1 or localhost). To share it, use an SSH remote tunnel.";
  if (!Number.isInteger(d.port) || d.port < 0 || d.port > 65535) e.port = "The port must be between 0 and 65535.";
  if (d.expire_minutes !== null && (!Number.isInteger(d.expire_minutes) || d.expire_minutes < 1 || d.expire_minutes > 1440)) e.expire_minutes = "Between 1 minute and 24 hours, or never.";
  if (d.type === "http_file_server") {
    if (!d.directory.trim()) e.directory = "Choose the folder to share.";
    else if (!/^([A-Za-z]:[\\/]|\/|\\\\)/.test(d.directory.trim())) e.directory = "The folder must be a full path.";
  } else {
    if (!d.path.startsWith("/") || /[\s?#\\]/.test(d.path) || d.path.split("/").includes("..") || d.path.length > 200) e.path = "Start with / and use no spaces, ?, # or ..";
    if (!Number.isInteger(d.max_body_kb) || d.max_body_kb < 1 || d.max_body_kb > 1024) e.max_body_kb = "Between 1 and 1024 KB.";
    if (!Number.isInteger(d.response_status) || d.response_status < 200 || d.response_status > 599) e.response_status = "Between 200 and 599.";
    if (new TextEncoder().encode(d.response_body).length > 4096) e.response_body = "At most 4096 bytes.";
    if (!Number.isInteger(d.history) || d.history < 10 || d.history > 500) e.history = "Keep between 10 and 500 requests.";
  }
  return e;
}

export type StateKey = "stopped" | "starting" | "running" | "stopping" | "failed";

export function stateOf(rt: ServiceRuntime | undefined): StateKey {
  return rt ? rt.status.state : "stopped";
}

export const STATE_TEXT: Record<StateKey, string> = { stopped: "Stopped", starting: "Starting", running: "Running", stopping: "Stopping", failed: "Failed" };

export function stateTone(s: StateKey): "success" | "neutral" | "warning" | "danger" {
  return s === "running" ? "success" : s === "failed" ? "danger" : s === "starting" || s === "stopping" ? "warning" : "neutral";
}

/** What the table shows in the Bind column: the live address while running, the saved one otherwise. */
export function bindText(d: LocalServiceDef, rt: ServiceRuntime | undefined): string {
  if (rt?.address && stateOf(rt) === "running") return rt.address;
  return `${d.bind_address}:${d.port === 0 ? "auto" : d.port}`;
}

export function failureText(rt: ServiceRuntime | undefined): string | null {
  return rt && rt.status.state === "failed" ? rt.status.message : null;
}

export function uptimeText(startedMs: number | null, now: number): string {
  if (startedMs === null) return "";
  const s = Math.max(0, Math.floor((now - startedMs) / 1000));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  return m < 60 ? `${m}m ${s % 60}s` : `${Math.floor(m / 60)}h ${m % 60}m`;
}

export function remainingText(expiresMs: number | null, now: number): string | null {
  if (expiresMs === null) return null;
  const s = Math.max(0, Math.round((expiresMs - now) / 1000));
  return s < 60 ? `${s}s left` : s < 3600 ? `${Math.ceil(s / 60)} min left` : `${Math.floor(s / 3600)}h ${Math.ceil((s % 3600) / 60)}m left`;
}

/** The address a webhook sender or browser would use, with the endpoint for a receiver. */
export function openUrl(d: LocalServiceDef, rt: ServiceRuntime | undefined): string | null {
  if (!rt?.url || stateOf(rt) !== "running") return null;
  return d.type === "webhook_receiver" ? rt.url + d.path : rt.url + "/";
}

export function entryTone(status: number): "success" | "warning" | "danger" | "neutral" {
  return status < 300 ? "success" : status < 400 ? "neutral" : status < 500 ? "warning" : "danger";
}

export function timeText(ms: number): string {
  return new Date(ms).toLocaleTimeString([], { hour12: false });
}

/** The port a running service listens on. */
export function portOf(rt: ServiceRuntime | undefined): number | null {
  const p = rt?.address?.split(":").pop();
  const n = p ? Number(p) : NaN;
  return Number.isInteger(n) && n > 0 ? n : null;
}

/**
 * A remote forward that would offer this service on an SSH server, to open in the tunnel form. Nothing is created
 * until the person saves it. The server's own settings decide who can reach the port it listens on.
 */
export function tunnelTemplate(d: LocalServiceDef, rt: ServiceRuntime | undefined, hostId: string): ForwardRule | null {
  const port = portOf(rt);
  if (port === null) return null;
  return { label: `${d.name} (share)`, host_id: hostId, auto_start: false, description: `Offers "${d.name}" from this computer on the SSH server`, kind: "remote", bind_addr: "127.0.0.1", bind_port: port, dest_host: "127.0.0.1", dest_port: port };
}

export const EXPIRY_CHOICES: { minutes: number | null; label: string }[] = [
  { minutes: 15, label: "15 minutes" },
  { minutes: 30, label: "30 minutes" },
  { minutes: 60, label: "1 hour" },
  { minutes: 240, label: "4 hours" },
  { minutes: 1440, label: "24 hours" },
  { minutes: null, label: "Until I stop it" },
];

/** The plain-words review before a service is created: what it will do and what it won't. */
export function reviewPoints(d: LocalServiceDef): string[] {
  const where = `${d.bind_address}:${d.port === 0 ? "a free port" : d.port}`;
  const out = [`It listens on ${where}, on this computer only. Other computers cannot connect to it.`];
  if (d.type === "http_file_server") {
    out.push(`It lets anyone on this computer download the files in ${d.directory || "the chosen folder"} and nothing outside it. It is read-only: nothing can be uploaded, changed or deleted.`);
    out.push(d.allow_hidden ? "Files and folders whose names start with a dot (such as .env or .git) are shared too." : "Files and folders whose names start with a dot (such as .env or .git) are not shared.");
    out.push(d.listing ? "A page lists the folder's files." : "There is no file listing; only exact file addresses work.");
  } else {
    out.push(`It answers requests to ${d.path} with status ${d.response_status}, and answers /health. It never runs anything because of a request.`);
    out.push(d.capture_body ? `It keeps a preview of each request body (up to ${d.max_body_kb} KB), with password and token fields hidden.` : "It keeps the size of each request body, not the body.");
    out.push(`Headers such as Authorization and Cookie are hidden. It keeps the last ${d.history} requests in memory only, and refuses bodies over ${d.max_body_kb} KB and more than 20 requests a second.`);
    out.push("GitHub, GitLab and other outside services cannot reach an address on this computer. To receive their webhooks you need a separate, protected way in.");
  }
  out.push(d.expire_minutes === null ? "It runs until you stop it, or until SSHVault locks or closes." : `It stops by itself after ${d.expire_minutes} minute${d.expire_minutes === 1 ? "" : "s"}.`);
  out.push("It does not start by itself: not when SSHVault opens, and not after a restart.");
  return out;
}
