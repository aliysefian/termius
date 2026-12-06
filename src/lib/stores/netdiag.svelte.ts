// Network Diagnostics state: the form of each tool, its last result, and the check in flight. It lives outside the
// page so that switching to a terminal and back finds what was typed and found. One check runs at a time, and it can
// be cancelled; a result is a snapshot with the time it was taken.

import * as api from "$lib/api";
import { hostProblem, parseHeaders, parseQuery, portProblem, urlProblem, type ToolId } from "$lib/nettools";
import { errorMessage, isApiError } from "$lib/types";

export type Outcome = { at: number; data?: unknown; error?: string };

class NetDiag {
  tool = $state<ToolId>("tcp");
  tcp = $state({ host: "", port: "443", timeout: 5 });
  dns = $state({ name: "", type: "A", timeout: 5 });
  http = $state({ method: "GET", url: "https://", headers: "", query: "", body: "", timeout: 15, follow: false });
  tls = $state({ host: "", port: "443", timeout: 10 });
  ports = $state({ address: "127.0.0.1", port: "8080" });
  results = $state<Partial<Record<ToolId, Outcome>>>({});
  running = $state<{ tool: ToolId; runId: string } | null>(null);
  formError = $state<string | null>(null);

  /** What is wrong with a tool's form, or null. */
  problem(tool: ToolId): string | null {
    switch (tool) {
      case "tcp":
        return hostProblem(this.tcp.host) ?? portProblem(this.tcp.port);
      case "dns":
        return hostProblem(this.dns.name);
      case "tls":
        return hostProblem(this.tls.host) ?? portProblem(this.tls.port);
      case "ports":
        return portProblem(this.ports.port);
      default:
        return urlProblem(this.http.url) ?? parseHeaders(this.http.headers).error ?? parseQuery(this.http.query).error;
    }
  }

  async run(tool: ToolId) {
    if (this.running) return;
    const problem = this.problem(tool);
    this.formError = problem;
    if (problem) return;
    const runId = crypto.randomUUID();
    this.running = { tool, runId };
    const ms = (s: number) => Math.round(Math.min(Math.max(s, 1), 30) * 1000);
    try {
      let data: unknown;
      if (tool === "tcp") data = await api.netTools.tcp(runId, this.tcp.host.trim(), Number(this.tcp.port), ms(this.tcp.timeout));
      else if (tool === "dns") data = await api.netTools.dns(runId, this.dns.name.trim(), this.dns.type, ms(this.dns.timeout));
      else if (tool === "tls") data = await api.netTools.tls(runId, this.tls.host.trim(), Number(this.tls.port), ms(this.tls.timeout));
      else if (tool === "ports") data = await api.netTools.port(this.ports.address, Number(this.ports.port));
      else {
        const h = this.http;
        data = await api.netTools.http(runId, {
          method: h.method,
          url: h.url.trim(),
          headers: parseHeaders(h.headers).pairs,
          query: parseQuery(h.query).pairs,
          body: h.body === "" ? null : h.body,
          timeout_ms: ms(h.timeout),
          follow_redirects: h.follow,
        });
      }
      this.results[tool] = { at: Date.now(), data };
    } catch (e) {
      this.results[tool] = { at: Date.now(), error: isApiError(e) && e.code === "cancelled" ? "Cancelled." : errorMessage(e) };
    } finally {
      this.running = null;
    }
  }

  async cancel() {
    const r = this.running;
    if (r) await api.netTools.cancel(r.runId).catch(() => {});
  }

  clear(tool: ToolId) {
    delete this.results[tool];
    this.formError = null;
  }
}

export const netDiag = new NetDiag();
