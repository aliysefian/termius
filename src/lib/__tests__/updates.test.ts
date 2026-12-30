// Which route an update takes: a build with an update-signing key must never install a file that was not checked
// against that key, whatever the release contains.
import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
const check = vi.fn();
const openUrl = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a), Channel: class {} }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/plugin-updater", () => ({ check: () => check() }));
vi.mock("@tauri-apps/plugin-process", () => ({ relaunch: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (u: string) => openUrl(u) }));

const { updates } = await import("$lib/stores/updates.svelte");

const release = (install: string) => ({ current: "1.0.0", latest: "1.1.0", newer: true, url: "https://example.test/r", notes: "", published_at: null, install, asset: { name: "file", size: 5 } });
const build = (enabled: boolean, can_install: boolean, install: string) =>
  invoke.mockImplementation(async (cmd: string) => (cmd === "updater_info" ? { enabled, can_install, version: "1.0.0" } : cmd === "release_check" ? release(install) : undefined));

beforeEach(() => {
  invoke.mockReset();
  check.mockReset();
  openUrl.mockReset();
  updates.info = null;
  updates.available = null;
});

describe("the route an update takes", () => {
  it("uses the signed feed when the build has a key", async () => {
    build(true, true, "appimage");
    check.mockResolvedValue({ version: "1.1.0", body: "", date: null });
    await updates.check();
    expect(updates.available?.install).toBe("signed");
  });

  it.each([
    ["the release has no signed feed", () => check.mockRejectedValue(new Error("404"))],
    ["the signed feed is older than the release", () => check.mockResolvedValue(null)],
  ])("a build with a key installs nothing when %s", async (_, feed) => {
    build(true, true, "appimage");
    feed();
    await updates.check();
    expect(updates.available).toMatchObject({ version: "1.1.0", install: "manual" });
    await updates.install();
    expect(openUrl).toHaveBeenCalledWith("https://example.test/r");
    expect(invoke.mock.calls.map((c) => c[0])).not.toContain("release_install");
  });

  it.each([
    ["a build without a key", false, false, "appimage"],
    ["a .deb install, which the signed updater does not cover", true, false, "deb"],
  ])("%s still updates from GitHub", async (_, enabled, can, kind) => {
    build(enabled, can, kind);
    await updates.check();
    expect(updates.available?.install).toBe(kind);
    expect(check).not.toHaveBeenCalled();
  });
});
