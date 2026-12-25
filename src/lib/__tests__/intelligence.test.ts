import { beforeEach, describe, expect, it, vi } from "vitest";
import { byUrgency, resolveRefs, usage, type AuditEntry, type HostReport, type Preview, mcpConfig } from "../intelligence";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a), Channel: class { onmessage: ((m: string) => void) | null = null; } }));

describe("names are put back only for display", () => {
  it("replaces known references and leaves the rest of the text alone", () => {
    const refs: [string, string][] = [["host_0000abcd", "a"], ["host_11112222", "gone"]];
    const out = resolveRefs("host_0000abcd and host_11112222, not host_99999999 or <img src=x>", refs, (id) => (id === "a" ? "web-1" : undefined));
    expect(out).toBe("web-1 and host_11112222, not host_99999999 or <img src=x>");
  });
});

describe("usage and ordering", () => {
  it("counts only requests that left, and adds only reported tokens", () => {
    const e = (event: string, input: number | null): AuditEntry => ({ at_ms: 1, event, provider_id: "p", model: null, reason: null, hosts: 1, duration_ms: 1, input_tokens: input, output_tokens: null });
    expect(usage([e("request_sent", 10), e("request_failed", null), e("request_blocked", 99), e("request_prepared", 99)])).toEqual([{ provider_id: "p", requests: 2, failed: 1, input: 10, output: 0 }]);
  });
  it("puts the worst host first", () => {
    const r = (host_id: string, status: HostReport["assessment"]["status"]) => ({ host_id, assessment: { status, score: null, findings: [] } }) as unknown as HostReport;
    expect(byUrgency([r("h", "healthy"), r("c", "critical"), r("o", "offline")]).map((x) => x.host_id)).toEqual(["o", "c", "h"]);
  });
});

describe("the store", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("drops a reply that arrives after the vault locked", async () => {
    const { intelligence } = await import("../stores/intelligence.svelte");
    let finish!: (v: unknown) => void;
    invoke.mockImplementation(() => new Promise((r) => (finish = r)));
    intelligence.preview = { id: "x", references: [], provider_name: "p", model: "m" } as unknown as Preview;
    const sending = intelligence.send(true);
    intelligence.reset();
    finish({ text: "late", usage: {}, duration_ms: 1 });
    await sending;
    expect(intelligence.turns).toEqual([]);
    expect(intelligence.partial).toBe("");
  });

  it("waits for approval when the backend asks for it, and sends at once when it does not", async () => {
    const { intelligence } = await import("../stores/intelligence.svelte");
    intelligence.reset();
    const commands: string[] = [];
    let requires = true;
    invoke.mockImplementation(async (cmd: string) => {
      commands.push(cmd);
      if (cmd === "intel_prepare") return { id: "x", references: [], provider_name: "p", model: "m", requires_approval: requires };
      return { text: "ok", usage: {}, duration_ms: 1 };
    });
    await intelligence.prepare("p", { kind: "preset", value: "summary" }, "q");
    expect(commands).toEqual(["intel_prepare"]);
    requires = false;
    await intelligence.prepare("p", { kind: "preset", value: "summary" }, "q");
    expect(commands).toContain("intel_send");
  });

  it("does not send without a prepared preview", async () => {
    const { intelligence } = await import("../stores/intelligence.svelte");
    intelligence.preview = null;
    await intelligence.send(true);
    expect(invoke).not.toHaveBeenCalled();
  });
});

describe("history", () => {
  it("shows an unknown figure as unknown and names rule changes", async () => {
    const { compareRows, describeChange } = await import("../intelligence");
    const facts = { reading: "Ok", cpu_pct: null, memory_pct: 40.4, disk_pct: 91, load_per_cpu_pct: null, containers: { total: 3, running: 2, failing: 1, restarting: 0 }, services: null };
    const rows = compareRows({ then: null, now: { at_ms: 1, facts } });
    expect(rows[0]).toEqual({ label: "CPU", then: "–", now: "–" });
    expect(rows[4].now).toBe("2/3, 1 failing");
    expect(describeChange({ kind: "appeared", rule: "disk_full" })).toBe("New: Disk filling up");
  });
});

describe("mcpConfig", () => {
  it("starts this program with the mcp argument and holds nothing else", () => {
    expect(JSON.parse(mcpConfig("/opt/sshvault"))).toEqual({ mcpServers: { sshvault: { command: "/opt/sshvault", args: ["mcp"] } } });
  });
});
