import { beforeEach, describe, expect, it, vi } from "vitest";

const calls: { cmd: string; args: unknown }[] = [];
const listeners = new Map<string, (e: { payload: unknown }) => void>();
let failNext: { code: string; message: string } | null = null;
let runtimes: Record<string, unknown> = {};
const def = { type: "webhook_receiver", name: "Hooks", bind_address: "127.0.0.1", port: 0, expire_minutes: 30, path: "/webhook", capture_body: false, max_body_kb: 64, response_status: 200, response_body: "{}", history: 100 };

vi.mock("@tauri-apps/api/core", () => ({
  Channel: class {},
  convertFileSrc: (s: string) => s,
  invoke: vi.fn(async (cmd: string, args: unknown) => {
    calls.push({ cmd, args });
    if (failNext && /start|stop|save/.test(cmd)) {
      const e = failNext;
      failNext = null;
      throw e;
    }
    switch (cmd) {
      case "list_local_services":
        return [{ id: "s1", rev: 3, deleted: false, data: def }];
      case "local_service_runtimes":
        return runtimes;
      case "local_service_activity":
        return [{ seq: 1, at_ms: 1, method: "POST", path: "/webhook", status: 200, size: 3, duration_ms: 1, note: null }];
      case "local_service_entry":
        return { seq: 1, at_ms: 1, method: "POST", path: "/webhook", status: 200, size: 3, duration_ms: 1, note: null, query: "", content_type: null, headers: [], body_preview: null };
      case "save_local_service":
        return { id: "s1", rev: 4, deleted: false, data: def };
      default:
        return null;
    }
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  emit: vi.fn(),
  listen: vi.fn(async (event: string, handler: (e: { payload: unknown }) => void) => {
    listeners.set(event, handler);
    return () => listeners.delete(event);
  }),
}));
const askMock = vi.fn(async () => true);
vi.mock("$lib/dialogs.svelte", () => ({ ask: (...a: unknown[]) => askMock(...(a as [])) }));

const { localServices } = await import("$lib/stores/localservices.svelte");
const { ui } = await import("$lib/stores/ui.svelte");

const running = { status: { state: "running" }, address: "127.0.0.1:9", url: "http://127.0.0.1:9", started_ms: 1, expires_ms: null, requests: 0, bytes: 0, note: null };

beforeEach(() => {
  calls.length = 0;
  runtimes = {};
  failNext = null;
  localServices.records = [];
  localServices.runtimes = {};
  localServices.pending = {};
  localServices.selectedId = null;
  askMock.mockClear();
});

describe("local services store", () => {
  it("a saved service with no runtime is listed as stopped", async () => {
    await localServices.load();
    expect(localServices.rows).toHaveLength(1);
    expect(localServices.rows[0].runtime).toBeUndefined();
    expect(localServices.runningCount).toBe(0);
  });

  it("shows running only after the backend says so", async () => {
    await localServices.load();
    const off = await localServices.subscribe();
    listeners.get("localservice:status")!({ payload: { id: "s1", runtime: running } });
    expect(localServices.runningCount).toBe(1);
    off();
    expect(listeners.has("localservice:status")).toBe(false);
  });

  it("a start that fails is reported to the person and does not stay pending", async () => {
    await localServices.load();
    ui.toasts.length = 0;
    failNext = { code: "service_start", message: "Port 8080 is already used by another program." };
    await localServices.start("s1");
    expect(localServices.pending["s1"]).toBeUndefined();
    expect(calls.some((c) => c.cmd === "local_service_start")).toBe(true);
    expect(ui.toasts.some((t) => t.kind === "error" && t.text.includes("Port 8080 is already used"))).toBe(true);
  });

  it("does not send a second start while one is pending", async () => {
    await localServices.load();
    localServices.pending["s1"] = "starting";
    await localServices.start("s1");
    expect(calls.filter((c) => c.cmd === "local_service_start")).toHaveLength(0);
  });

  it("saves with the revision it loaded", async () => {
    await localServices.load();
    await localServices.save("s1", { ...def } as never);
    const save = calls.find((c) => c.cmd === "save_local_service")!;
    expect(save.args).toMatchObject({ id: "s1", baseRev: 3 });
  });

  it("selecting loads that service's activity, and an entry opens on demand", async () => {
    await localServices.load();
    await localServices.select("s1");
    expect(localServices.activity).toHaveLength(1);
    await localServices.openEntry(1);
    expect(localServices.entry?.path).toBe("/webhook");
    await localServices.select(null);
    expect(localServices.entry).toBeNull();
    expect(localServices.activity).toEqual([]);
  });

  it("delete asks first and does nothing when declined", async () => {
    await localServices.load();
    askMock.mockResolvedValueOnce(false);
    await localServices.remove("s1");
    expect(calls.some((c) => c.cmd === "delete_local_service")).toBe(false);
    await localServices.remove("s1");
    expect(calls.find((c) => c.cmd === "delete_local_service")?.args).toMatchObject({ id: "s1", baseRev: 3 });
  });

  it("filters by name", async () => {
    await localServices.load();
    localServices.query = "hook";
    expect(localServices.shown).toHaveLength(1);
    localServices.query = "zzz";
    expect(localServices.shown).toHaveLength(0);
    localServices.query = "";
  });
});
