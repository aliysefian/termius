// Moving a terminal to another window: which terminals can move, what the main window does when one arrives or leaves,
// and that letting go of a terminal never ends its session.
import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn(async (..._a: unknown[]) => null as unknown);
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a), Channel: class { constructor(public cb: (m: unknown) => void) {} }, convertFileSrc: (p: string) => p }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}), emit: vi.fn() }));

const { ui } = await import("$lib/stores/ui.svelte");
const { whyNotDetachable, terminals, isDetachedLabel } = await import("$lib/detach");
const { closePane } = await import("$lib/terminalio");

const tab = (panes: unknown[]) => ({ id: "t1", title: "web-01", panes, layout: { kind: "leaf", paneId: "p1" }, activePaneId: "p1" }) as never;
const ssh = { id: "p1", target: { kind: "host", hostId: "h1" } };

describe("which terminals can move", () => {
  it("an SSH terminal can", () => {
    expect(whyNotDetachable(tab([ssh]), { protocol: "ssh" } as never, false)).toBeNull();
    expect(whyNotDetachable(tab([ssh]), undefined, false)).toBeNull();
    expect(whyNotDetachable(tab([{ id: "p2", target: { kind: "adhoc", adhoc: { hostname: "h", port: 22, username: "u" } } }]), undefined, false)).toBeNull();
  });
  it("says why a tab cannot, instead of hiding the choice", () => {
    expect(whyNotDetachable(tab([ssh, { ...ssh, id: "p2" }]), undefined, false)).toMatch(/split panes/);
    expect(whyNotDetachable(tab([{ id: "l", target: { kind: "local" } }]), undefined, false)).toMatch(/this computer/);
    expect(whyNotDetachable(tab([{ id: "s", target: { kind: "serial", config: {} } }]), undefined, false)).toMatch(/serial/);
    expect(whyNotDetachable(tab([ssh]), { protocol: "telnet" } as never, false)).toMatch(/SSH/);
    expect(whyNotDetachable(tab([ssh]), { protocol: "ssh", mosh: true } as never, false)).toMatch(/Mosh/);
    expect(whyNotDetachable(tab([ssh]), { protocol: "ssh" } as never, true)).toMatch(/control mode/);
  });
  it("recognises a detached window by its label", () => {
    expect(isDetachedLabel("term-3")).toBe(true);
    expect(isDetachedLabel("main")).toBe(false);
  });
});

describe("a terminal arriving in, and leaving, a window", () => {
  beforeEach(() => {
    ui.tabs = [];
    ui.activeTabId = null;
    ui.paneInfo = {};
    invoke.mockClear();
  });
  const arriving = { id: "pane-9", target: { kind: "host", hostId: "h1" } } as never;

  it("shows up as a tab that takes the session over instead of connecting", () => {
    ui.adoptPane(arriving, "web-01");
    expect(ui.tabs).toHaveLength(1);
    expect(ui.tabs[0].panes[0]).toMatchObject({ id: "pane-9", attach: true });
    expect(ui.activeTabId).toBe(ui.tabs[0].id);
  });
  it("is not added twice when it is announced twice", () => {
    ui.adoptPane(arriving, "web-01");
    ui.adoptPane(arriving, "web-01");
    expect(ui.tabs).toHaveLength(1);
  });
  it("leaves without ending the session: the tab goes and nothing is disconnected", async () => {
    ui.adoptPane(arriving, "web-01");
    ui.adoptPane({ id: "pane-10", target: { kind: "host", hostId: "h2" } } as never, "db-01");
    ui.activeTabId = ui.tabs[0].id;
    ui.releasePane("pane-9");
    expect(ui.tabs.map((t) => t.panes[0].id)).toEqual(["pane-10"]);
    expect(ui.activeTabId).toBe(ui.tabs[0].id);
    // The pane's component closes its view as it goes: for a released pane that does not reach the backend.
    await closePane({ id: "pane-9", target: { kind: "host", hostId: "h1" } } as never);
    expect(invoke).not.toHaveBeenCalledWith("ssh_disconnect", expect.anything());
    // A pane that was not released is closed for real.
    await closePane({ id: "pane-10", target: { kind: "host", hostId: "h2" } } as never);
    expect(invoke).toHaveBeenCalledWith("ssh_disconnect", { paneId: "pane-10" });
  });
  it("letting go of a terminal this window does not have does nothing", () => {
    ui.adoptPane(arriving, "web-01");
    ui.releasePane("not-here");
    expect(ui.tabs).toHaveLength(1);
  });
});

describe("the calls", () => {
  beforeEach(() => invoke.mockClear());
  it("asks for a move with what the new window needs, and for a new window with no target", async () => {
    invoke.mockResolvedValueOnce({ to: "term-1" });
    await terminals.move("p1", null, "web-01", { id: "p1", target: { kind: "host", hostId: "h1" } });
    expect(invoke).toHaveBeenCalledWith("terminal_move", { paneId: "p1", to: null, title: "web-01", info: { id: "p1", target: { kind: "host", hostId: "h1" } } });
  });
  it("attaching hands the backend a channel and turns what arrives into bytes, large or small", async () => {
    const got: number[][] = [];
    invoke.mockResolvedValueOnce({ total: 0, replayed: 0, truncated: false, alt_screen: false, status: null });
    await terminals.attach("p1", (b) => got.push([...b]));
    const [cmd, args] = invoke.mock.calls[0] as [string, { paneId: string; onData: { cb: (m: unknown) => void } }];
    expect(cmd).toBe("terminal_attach");
    args.onData.cb(new Uint8Array([104, 105]).buffer);
    args.onData.cb([111, 107]);
    expect(got).toEqual([[104, 105], [111, 107]]);
  });
});
