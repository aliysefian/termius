import { describe, expect, it } from "vitest";
import { connectTarget, defaultPatches, dissolvePatches, groupPatches, renamePatches, serverGroups, suggestions, ungroupPatch, type HostRecord } from "../servers";
import type { Host } from "../types";

const host = (id: string, label: string, over: Partial<Host> = {}, deleted = false): HostRecord => ({
  id,
  rev: 1,
  updated_at: 1,
  deleted,
  device_id: "d",
  data: { label, hostname: "ranovarte.net", port: 22, group: "", tags: [], notes: "", ...over },
});
const link = (id: string, name: string, dflt = false) => ({ id, name, ...(dflt ? { default: true } : {}) });

const ALI = host("h-ali", "ranovarte.net (Ali)", { identity_id: "i-ali", port: 22 });
const ARASH = host("h-arash", "ranovarte.net (arash)", { identity_id: "i-arash", port: 2222, jump_host_id: "h-jump" });
const SAEED = host("h-saeed", "ranovarte.net (saeed)", { identity_id: "i-saeed" });

describe("servers are only what the person grouped", () => {
  it("never groups on its own: hosts with the same address stay separate hosts", () => {
    expect(serverGroups([ALI, ARASH, SAEED]).size).toBe(0);
  });
  it("collects the members that carry one server id, ignoring deleted and unreadable records", () => {
    const hosts = [
      host("b", "b", { server: link("s1", "ranovarte.net") }),
      host("a", "a", { server: link("s1", "ranovarte.net") }),
      host("gone", "gone", { server: link("s1", "ranovarte.net") }, true),
      { ...host("x", "x"), data: undefined },
      host("other", "o", { server: link("s2", "gitlab") }),
    ];
    const g = serverGroups(hosts);
    expect([...g.keys()].sort()).toEqual(["s1", "s2"]);
    expect(g.get("s1")!.members.map((m) => m.id)).toEqual(["a", "b"]);
  });
  it("settles a name or default that members disagree on by a fixed rule, whatever the order", () => {
    const a = host("a", "a", { server: link("s", "Old name", true) });
    const b = host("b", "b", { server: link("s", "New name", true) });
    const c = host("c", "c", { server: link("s", "Third") });
    for (const order of [[a, b, c], [c, b, a], [b, c, a]]) {
      const g = serverGroups(order).get("s")!;
      expect(g.defaultId).toBe("a");
      expect(g.name).toBe("Old name");
      expect(g.members[0].id).toBe("a");
    }
    const none = serverGroups([host("z", "z", { server: link("s", "N2") }), host("y", "y", { server: link("s", "N1") })]).get("s")!;
    expect(none.defaultId).toBeNull();
    expect(none.name).toBe("N1");
  });
});

describe("grouping changes only the grouping", () => {
  it("adds the server link and leaves every connection setting as it was", () => {
    const [p] = groupPatches([ARASH], ["h-arash"], " ranovarte.net ", "s1");
    expect(p.data.server).toEqual({ id: "s1", name: "ranovarte.net" });
    expect({ ...p.data, server: undefined }).toEqual({ ...ARASH.data, server: undefined });
    expect(p.data.port).toBe(2222);
    expect(p.data.identity_id).toBe("i-arash");
    expect(p.data.jump_host_id).toBe("h-jump");
    expect(p.id).toBe("h-arash");
  });
  it("starts one new server for the picked hosts only, and leaves the others alone", () => {
    const ps = groupPatches([ALI, ARASH, SAEED], ["h-ali", "h-arash"], "ranovarte.net", undefined, () => "new-id");
    expect(ps.map((p) => p.id)).toEqual(["h-ali", "h-arash"]);
    expect(new Set(ps.map((p) => p.data.server?.id))).toEqual(new Set(["new-id"]));
    expect(ps.every((p) => !p.data.server?.default)).toBe(true);
  });
  it("keeps a member's default mark when it is grouped again into the same server", () => {
    const d = host("d", "d", { server: link("s", "S", true) });
    expect(groupPatches([d], ["d"], "S2", "s")[0].data.server).toEqual({ id: "s", name: "S2", default: true });
  });
  it("ungrouping removes the link and nothing else, and does nothing for a host that has none", () => {
    const m = host("m", "m", { server: link("s", "S", true), port: 2200, identity_id: "i" });
    const [p] = ungroupPatch(m);
    expect("server" in p.data).toBe(false);
    const { server: _s, ...rest } = m.data!;
    expect(p.data).toEqual(rest);
    expect(ungroupPatch(ALI)).toEqual([]);
  });
  it("dissolving a server frees every member, and the group is gone", () => {
    const hosts = [host("a", "a", { server: link("s", "S", true) }), host("b", "b", { server: link("s", "S") })];
    const patches = dissolvePatches(serverGroups(hosts).get("s")!);
    expect(patches.map((p) => p.id).sort()).toEqual(["a", "b"]);
    const after = hosts.map((h) => ({ ...h, data: patches.find((p) => p.id === h.id)!.data }));
    expect(serverGroups(after).size).toBe(0);
    expect(after.every((h) => h.data!.hostname === "ranovarte.net")).toBe(true);
  });
  it("renames on every member, skipping ones that already have the name, and ignores an empty name", () => {
    const g = serverGroups([host("a", "a", { server: link("s", "Old", true) }), host("b", "b", { server: link("s", "New") })]).get("s")!;
    expect(renamePatches(g, "New").map((p) => p.id)).toEqual(["a"]);
    expect(renamePatches(g, "  ")).toEqual([]);
    expect(renamePatches(g, "X")[0].data.server).toEqual({ id: "s", name: "X", default: true });
  });
});

describe("the default connection", () => {
  const group = () => serverGroups([host("a", "a", { server: link("s", "S", true) }), host("b", "b", { server: link("s", "S") })]).get("s")!;
  it("is exactly one member after a change", () => {
    const ps = defaultPatches(group(), "b");
    const after = [host("a", "a", ps.find((p) => p.id === "a")!.data), host("b", "b", ps.find((p) => p.id === "b")!.data)];
    const g = serverGroups(after).get("s")!;
    expect(g.defaultId).toBe("b");
    expect(after.filter((h) => h.data!.server?.default).length).toBe(1);
  });
  it("writes nothing when the member already is the default, and can be cleared", () => {
    expect(defaultPatches(group(), "a")).toEqual([]);
    const cleared = defaultPatches(group(), null);
    expect(cleared.map((p) => p.id)).toEqual(["a"]);
    expect(cleared[0].data.server?.default).toBeUndefined();
  });
  it("is what a plain Connect uses, and with none marked nothing is chosen, never a guessed account", () => {
    expect(connectTarget(group())).toBe("a");
    const none = serverGroups([host("root", "root", { server: link("s", "S") }), host("ali", "ali", { server: link("s", "S") })]).get("s")!;
    expect(connectTarget(none)).toBeNull();
  });
  it("removing the default leaves no default, so the person is asked", () => {
    const hosts = [host("a", "a", { server: link("s", "S", true) }), host("b", "b", { server: link("s", "S") })];
    const patch = ungroupPatch(hosts[0]);
    const g = serverGroups([{ ...hosts[0], data: patch[0].data }, hosts[1]]).get("s");
    expect(g!.members.map((m) => m.id)).toEqual(["b"]);
    expect(connectTarget(g!)).toBeNull();
  });
});

describe("suggestions", () => {
  it("offers hosts with the same address, but only as a suggestion, and never groups them", () => {
    const s = suggestions([ALI, ARASH, SAEED, host("o", "other", { hostname: "gitlab.example.com" })]);
    expect(s).toHaveLength(1);
    expect(s[0].ids).toEqual(["h-ali", "h-arash", "h-saeed"]);
  });
  it("skips grouped, deleted and non-SSH hosts, and what was dismissed", () => {
    const hosts = [host("a", "a"), host("b", "b", { server: link("s", "S") }), host("c", "c", {}, true), host("d", "d", { protocol: "rdp" })];
    expect(suggestions(hosts)).toEqual([]);
    const two = [ALI, ARASH];
    const [one] = suggestions(two);
    expect(suggestions(two, new Set([one.key]))).toEqual([]);
  });
});

import { buildTree, flattenTree, serverPath } from "../tree";

describe("the host tree with servers", () => {
  const members = () => [
    host("h-ali", "ranovarte.net (Ali)", { group: "Prod", server: link("s", "ranovarte.net") }),
    host("h-root", "ranovarte.net", { group: "Prod", server: link("s", "ranovarte.net", true) }),
    host("h-arash", "ranovarte.net (arash)", { group: "Other/Deep", server: link("s", "ranovarte.net") }),
    host("plain", "gitlab", { group: "Prod", hostname: "gitlab" }),
  ];
  it("shows one server node with its accounts, default first, filed where its first member is", () => {
    const tree = buildTree(members());
    const prod = tree.children.find((c) => c.path === "Prod")!;
    const srv = prod.children.find((c) => c.server)!;
    expect(srv.path).toBe(serverPath("s"));
    expect(srv.name).toBe("ranovarte.net");
    expect(srv.server).toEqual({ id: "s", defaultId: "h-root" });
    expect(srv.hosts.map((h) => h.id)).toEqual(["h-root", "h-ali", "h-arash"]);
    expect(prod.hosts.map((h) => h.id)).toEqual(["plain"]);
  });
  it("makes no folder for a member's own group when the server sits elsewhere", () => {
    const tree = buildTree(members());
    expect(tree.children.map((c) => c.path)).toEqual(["Prod"]);
  });
  it("flattens to the server row followed by its accounts, so keyboard navigation sees exactly what is drawn", () => {
    const rows = flattenTree(buildTree(members()), new Set());
    expect(rows.map((r) => r.key)).toEqual(["g:Prod", "g:srv:s", "h:h-root", "h:h-ali", "h:h-arash", "h:plain"]);
    expect(flattenTree(buildTree(members()), new Set([serverPath("s")])).map((r) => r.key)).toEqual(["g:Prod", "g:srv:s", "h:plain"]);
  });
  it("is the ordinary list when nothing is grouped, and shows a lone member as a plain host", () => {
    const plain = [ALI, ARASH];
    const t = buildTree(plain);
    expect(t.children).toEqual([]);
    expect(t.hosts.map((h) => h.id).sort()).toEqual(["h-ali", "h-arash"]);
    const lone = buildTree(members().slice(0, 1).concat(members().slice(3)), "name", members());
    expect(lone.children.flatMap((c) => c.children).length).toBe(0);
    expect(lone.children[0].hosts.map((h) => h.id).sort()).toEqual(["h-ali", "plain"]);
  });
  it("keeps the server's name while a search shows only some accounts", () => {
    const all = members();
    const tree = buildTree([all[0], all[2]], "name", all);
    const srv = tree.children.flatMap((c) => c.children).find((c) => c.server)!;
    expect(srv.name).toBe("ranovarte.net");
    expect(srv.server!.defaultId).toBe("h-root");
  });
});

import { accountName, accountSummary, authKind } from "../accounts";
import type { Identity } from "../types";

describe("accounts", () => {
  const id = (auth: Identity["auth"], username = "ali"): Identity => ({ label: "x", username, auth, notes: "" });
  it("names the authentication without touching a secret", () => {
    expect(authKind(id({ type: "password", password: "hunter2" }))).toBe("password");
    expect(authKind(id({ type: "key", key_id: "k" }))).toBe("key");
    expect(authKind(id({ type: "private_key", private_key: "-----BEGIN" }))).toBe("key");
    expect(authKind(id({ type: "key_file", path: "/k" }))).toBe("key");
    expect(authKind(id({ type: "agent" }))).toBe("agent");
    expect(authKind(undefined)).toBe("ask");
  });
  it("describes an account as who, how and where, with no secret in it", () => {
    const h = ARASH.data!;
    const s = accountSummary(h, id({ type: "password", password: "hunter2" }, "arash"));
    expect(s).toBe("arash · Password · ranovarte.net:2222");
    expect(s).not.toContain("hunter2");
    expect(accountName(h, undefined)).toBe("ranovarte.net (arash)");
  });
});
