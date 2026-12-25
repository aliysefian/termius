import { describe, expect, it } from "vitest";
import { ALWAYS_SHOWN, RAIL_GROUPS, arrange, move } from "../railitems";

const names = (g: { view: string }[][]) => g.map((x) => x.map((i) => i.view));

describe("the rail", () => {
  it("has each page once, and Hosts can't be put away", () => {
    const all = RAIL_GROUPS.flat().map((i) => i.view);
    expect(new Set(all).size).toBe(all.length);
    expect(ALWAYS_SHOWN).toContain("hosts");
  });

  it("is drawn as given when nothing is chosen", () => {
    const r = arrange(RAIL_GROUPS, [], []);
    expect(names(r.groups)).toEqual(names(RAIL_GROUPS));
    expect(r.away).toEqual([]);
  });

  it("applies an order inside a group only, and leaves unnamed entries where they were, after the named ones", () => {
    const r = arrange(RAIL_GROUPS, ["forwarding", "snippets"], []);
    expect(names(r.groups)[1]).toEqual(["forwarding", "snippets", "sftp"]);
    expect(names(r.groups)[0]).toEqual(["dashboard", "hosts", "favorites", "fleetlist", "infra", "intelligence"]);
    // An entry named for another group does not pull across.
    expect(names(arrange(RAIL_GROUPS, ["ops", "snippets"], []).groups)[1]).toEqual(["snippets", "sftp", "forwarding"]);
  });

  it("takes hidden entries out and hands them back, keeps a group's line only while it has entries", () => {
    const r = arrange(RAIL_GROUPS, [], ["databases", "containers", "ops", "tmux", "runbooks", "monitoring", "favorites", "fleetlist", "infra", "intelligence"]);
    expect(r.away.map((i) => i.view)).toEqual(["favorites", "fleetlist", "infra", "intelligence", "databases", "containers", "ops", "tmux", "runbooks", "monitoring"]);
    expect(names(r.groups)).toEqual([["dashboard", "hosts"], ["snippets", "sftp", "forwarding"]]);
  });

  it("never hides Hosts, and ignores names it doesn't know", () => {
    const r = arrange(RAIL_GROUPS, ["nonsense", "hosts"], ["hosts", "nothing"]);
    expect(names(r.groups)[0][0]).toBe("hosts");
    expect(r.away).toEqual([]);
  });

  it("moves an entry up or down within its group, and stops at the ends", () => {
    let order: string[] = [];
    order = move(RAIL_GROUPS, order, "forwarding", -1);
    expect(names(arrange(RAIL_GROUPS, order, []).groups)[1]).toEqual(["snippets", "forwarding", "sftp"]);
    order = move(RAIL_GROUPS, order, "forwarding", -1);
    expect(names(arrange(RAIL_GROUPS, order, []).groups)[1]).toEqual(["forwarding", "snippets", "sftp"]);
    expect(move(RAIL_GROUPS, order, "forwarding", -1)).toBe(order);
    order = move(RAIL_GROUPS, order, "sftp", 1);
    expect(move(RAIL_GROUPS, order, "sftp", 1)).toBe(order);
    // Another group's order is kept.
    order = move(RAIL_GROUPS, order, "ops", -1);
    expect(names(arrange(RAIL_GROUPS, order, []).groups)).toEqual([["dashboard", "hosts", "favorites", "fleetlist", "infra", "intelligence"], ["forwarding", "snippets", "sftp"], ["databases", "ops", "containers", "tmux", "runbooks", "monitoring"]]);
    expect(move(RAIL_GROUPS, ["x"], "unknown" as never, 1)).toEqual(["x"]);
  });
});

describe("every entry can be named", () => {
  it("has an English name for each rail entry, so no icon is ever drawn without a label or tooltip", async () => {
    const { en } = await import("$lib/i18n/en");
    const { translate } = await import("$lib/i18n/index.svelte");
    for (const g of RAIL_GROUPS) {
      for (const item of g) {
        const key = `rail.${item.view}` as keyof typeof en;
        expect(en[key], `rail.${item.view}`).toBeTruthy();
        expect(translate("de", key)).toBeTruthy();
        expect(translate("fa", key)).toBeTruthy();
      }
    }
  });
});

describe("the Infra entry", () => {
  it("is short on the rail but keeps its full name for the tooltip and screen readers", () => {
    const item = RAIL_GROUPS.flat().find((i) => i.view === "infra");
    expect(item?.label).toBe("Infra");
    expect(item?.tip).toBe("Infrastructure Explorer");
  });
  it("is called Infra in English", async () => {
    const { en } = await import("$lib/i18n/en");
    expect(en["rail.infra"]).toBe("Infra");
  });
});
