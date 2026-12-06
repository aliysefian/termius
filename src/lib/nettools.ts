// Pure helpers for the network diagnostics page: reading what the person typed, and turning results into words.
import type { CertOut, DnsResult, HttpOut, PortOut, TcpResult, TlsOut } from "./types";

export type ToolId = "tcp" | "dns" | "http" | "tls" | "ports";

export const TOOLS: { id: ToolId; label: string; hint: string }[] = [
  { id: "tcp", label: "TCP Check", hint: "Does a host accept a connection on a port?" },
  { id: "dns", label: "DNS", hint: "Look up A, AAAA, CNAME, MX, TXT or NS records." },
  { id: "http", label: "HTTP", hint: "Send one request and read the answer." },
  { id: "tls", label: "TLS", hint: "Read a server's certificate and check it." },
  { id: "ports", label: "Local Port", hint: "Can this computer listen on a port?" },
];

/** A host name or IP address: no scheme, path or spaces. Returns why not, or null. */
export function hostProblem(host: string): string | null {
  const h = host.trim();
  if (!h) return "Enter a host name or IP address.";
  if (h.length > 253 || /[\s/\\@?#%]/.test(h) || h.startsWith("-") || h.includes("://")) return "That is not a valid host name or IP address.";
  return null;
}

export function portProblem(port: number | string, allowZero = false): string | null {
  const n = typeof port === "number" ? port : Number(port);
  if (!Number.isInteger(n) || n < (allowZero ? 0 : 1) || n > 65535) return `The port must be between ${allowZero ? 0 : 1} and 65535.`;
  return null;
}

/** `Name: value` per line. A line that isn't one is reported with its number. */
export function parseHeaders(text: string): { pairs: [string, string][]; error: string | null } {
  const pairs: [string, string][] = [];
  const lines = text.split("\n");
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i].trim();
    if (!line) continue;
    const at = line.indexOf(":");
    const name = at > 0 ? line.slice(0, at).trim() : "";
    if (!name || !/^[A-Za-z0-9_-]+$/.test(name)) return { pairs, error: `Line ${i + 1} is not "Name: value".` };
    pairs.push([name, line.slice(at + 1).trim()]);
  }
  return { pairs, error: pairs.length > 50 ? "Use at most 50 headers." : null };
}

/** `key=value` per line (a line without `=` is a key with an empty value). */
export function parseQuery(text: string): { pairs: [string, string][]; error: string | null } {
  const pairs: [string, string][] = [];
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line) continue;
    const at = line.indexOf("=");
    pairs.push(at < 0 ? [line, ""] : [line.slice(0, at).trim(), line.slice(at + 1).trim()]);
  }
  return { pairs, error: pairs.length > 50 ? "Use at most 50 parameters." : null };
}

export function urlProblem(url: string): string | null {
  const u = url.trim();
  if (!/^https?:\/\//i.test(u)) return "Enter an http:// or https:// address.";
  try {
    const parsed = new URL(u);
    if (parsed.username || parsed.password) return "Don't put a user name or password in the address; use a header.";
  } catch {
    return "That is not a valid address.";
  }
  return null;
}

export function formatBytes(n: number, atLeast = false): string {
  const text = n < 1024 ? `${n} B` : n < 1024 * 1024 ? `${(n / 1024).toFixed(1)} KiB` : `${(n / 1024 / 1024).toFixed(1)} MiB`;
  return atLeast ? `at least ${text}` : text;
}

export function statusTone(code: number): "success" | "warning" | "danger" | "neutral" {
  if (code >= 200 && code < 300) return "success";
  if (code >= 300 && code < 400) return "neutral";
  if (code >= 400 && code < 500) return "warning";
  return "danger";
}

export function certTone(days: number | null): "success" | "warning" | "danger" | "neutral" {
  if (days === null) return "neutral";
  if (days < 0) return "danger";
  return days < 14 ? "warning" : "success";
}

export function certExpiryText(days: number | null): string {
  if (days === null) return "unknown";
  if (days < 0) return `expired ${-days} day${days === -1 ? "" : "s"} ago`;
  return days === 0 ? "expires today" : `${days} day${days === 1 ? "" : "s"} left`;
}

/** One sentence that doesn't mistake "not expired" for "trusted". */
export function tlsVerdict(r: TlsOut): { tone: "success" | "danger" | "warning"; text: string } {
  if (r.error) return { tone: "danger", text: r.error };
  if (r.verified) return { tone: "success", text: "The certificate chain and name are trusted by this computer." };
  return { tone: "danger", text: `Not trusted: ${r.verify_error ?? "the certificate could not be verified"}. The details below are what the server presented.` };
}

export function dnsSummary(r: DnsResult): string {
  switch (r.status) {
    case "ok":
      return `${r.records.length} ${r.record_type} record${r.records.length === 1 ? "" : "s"} for ${r.name}`;
    case "no_records":
      return `${r.name} exists but has no ${r.record_type} records`;
    case "not_found":
      return `${r.name} does not exist`;
    default:
      return r.error ?? "The lookup failed";
  }
}

export const PORT_TEXT: Record<PortOut["state"], string> = {
  available: "Available",
  in_use: "Already in use",
  permission_denied: "Permission denied",
  invalid_address: "Invalid address",
};

export function tcpSummary(r: TcpResult): string {
  return r.connected_to ? `Connected to ${r.connected_to} in ${r.connect_ms} ms. This only shows that something is listening, not that the service works.` : (r.error ?? "Could not connect.");
}

function certLines(c: CertOut, i: number): string[] {
  return [`Certificate ${i + 1}${self(c)}`, `  Subject: ${c.subject}`, `  Issuer: ${c.issuer}`, `  Valid: ${c.not_before} to ${c.not_after} (${certExpiryText(c.days_left)})`, ...(c.dns_names.length ? [`  Names: ${c.dns_names.join(", ")}`] : []), `  SHA-256: ${c.fingerprint_sha256}`];
}
const self = (c: CertOut) => (c.self_signed ? " (self-signed)" : "");

/** A result as plain text, for the clipboard. Credentials are already hidden by the backend. */
export function resultText(kind: ToolId, r: unknown): string {
  switch (kind) {
    case "tcp": {
      const t = r as TcpResult;
      return [`TCP ${t.host}:${t.port}`, `Addresses: ${t.addresses.join(", ") || "none"}`, tcpSummary(t)].join("\n");
    }
    case "dns": {
      const d = r as DnsResult;
      return [`DNS ${d.record_type} ${d.name}`, dnsSummary(d), ...d.records.map((x) => `${x.name} ${x.ttl} ${x.data}`), `Resolvers: ${d.resolvers.join(", ") || "system"}`, `${d.ms} ms`].join("\n");
    }
    case "http": {
      const h = r as HttpOut;
      return [`HTTP ${h.status} ${h.reason} (${h.duration_ms} ms, ${formatBytes(h.size, h.size_capped)})`, `URL: ${h.final_url}`, ...h.headers.map(([k, v]) => `${k}: ${v}`), "", h.body_preview].join("\n");
    }
    case "tls": {
      const t = r as TlsOut;
      return [`TLS ${t.host}:${t.port}`, tlsVerdict(t).text, `Protocol: ${t.protocol ?? "unknown"}`, ...t.chain.flatMap(certLines)].join("\n");
    }
    default: {
      const p = r as PortOut;
      return `${p.address}:${p.port}: ${PORT_TEXT[p.state]}. ${p.detail}`;
    }
  }
}
