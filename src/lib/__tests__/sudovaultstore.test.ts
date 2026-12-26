// The vault store and the sudo password: the form's choice reaches the backend, a deleted credential is let go of, and
// the Keychain counts a host that uses one for sudo.
import { beforeEach, describe, expect, it, vi } from "vitest";

const calls: [string, Record<string, unknown>][] = [];

vi.mock("@tauri-apps/api/core", () => ({
  Channel: class {},
  convertFileSrc: (p: string) => p,
  invoke: vi.fn(async (cmd: string, args: Record<string, unknown> = {}) => {
    calls.push([cmd, args]);
    if (cmd === "save_host_with_credentials") return { host: { id: "h1", rev: 2, updated_at: 2, deleted: false, data: args.host }, public_key: null };
    if (cmd === "sudo_fill_set_enabled") return { enabled: args.enabled };
    if (cmd.startsWith("list_")) return [];
    return null;
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({ emit: vi.fn(), listen: vi.fn(async () => () => {}) }));

const { vaultStore } = await import("$lib/stores/vault.svelte");

const host = (id: string, identity_id?: string, sudoRef?: string) => ({
  id,
  rev: 1,
  updated_at: 1,
  deleted: false,
  data: { label: id, hostname: "h", port: 22, group: "", tags: [], notes: "", favorite: false, identity_id, sudo: { mode: "ask", identity_id: sudoRef } },
});

beforeEach(() => {
  calls.length = 0;
  vaultStore.hosts = [host("h1", "login", "root-pw"), host("h2", "root-pw", "root-pw"), host("h3", "login")] as never;
});

describe("sudo password in the vault store", () => {
  it("passes the form's choice through, and keeps what is saved when none is given", async () => {
    const data = vaultStore.hosts[0].data!;
    await vaultStore.saveHostWithCredentials("h1", data, { mode: "keep" }, 1, { mode: "password", password: "example-only" });
    await vaultStore.saveHostWithCredentials("h1", data, { mode: "keep" }, 1);
    const sent = calls.filter(([c]) => c === "save_host_with_credentials").map(([, a]) => a.sudo);
    expect(sent).toEqual([{ mode: "password", password: "example-only" }, { mode: "keep" }]);
  });

  it("counts a host once, whether it uses a credential to log in, for sudo or both", () => {
    expect(vaultStore.identityUsage("root-pw")).toBe(2);
    expect(vaultStore.identityUsage("login")).toBe(2);
    expect(vaultStore.identityUsage("unused")).toBe(0);
  });

  it("lets go of a deleted credential, and switches sudo off rather than fall back to the login password", async () => {
    await vaultStore.deleteIdentity("root-pw");
    expect(vaultStore.hosts.map((h) => [h.data!.identity_id, h.data!.sudo?.identity_id])).toEqual([
      ["login", undefined],
      [undefined, undefined],
      ["login", undefined],
    ]);
    // "ask" with no credential means the login password, so a host that lost its credential must not be left on it.
    expect(vaultStore.hosts.map((h) => h.data!.sudo?.mode ?? "off")).toEqual(["off", "off", "ask"]);
  });

  it("is off until the backend says it was switched on", async () => {
    expect(vaultStore.sudoFillStatus?.enabled ?? false).toBe(false);
    await vaultStore.setSudoFillEnabled(true);
    expect(calls.at(-1)).toEqual(["sudo_fill_set_enabled", { enabled: true }]);
    expect(vaultStore.sudoFillStatus?.enabled).toBe(true);
    vaultStore.clearRecords();
    expect(vaultStore.sudoFillStatus).toBeNull();
  });
});
