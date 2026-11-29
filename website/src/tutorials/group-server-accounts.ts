import type { TutorialDefinition } from "@/engine/types";
import { makeHelpers } from "./helpers";

const { click, move, toast, type, wait } = makeHelpers(2);

const def: TutorialDefinition = {
  id: "group-server-accounts",
  initial: { view: "server-grouping" },
  cursorStart: { x: 0.88, y: 0.84 },
  posterTime: 26000,
  steps: [
    wait(700, { chapter: "Select the connections", note: "These two saved connections reach the same machine with different accounts and routes." }),
    move("server-select-prod-api", 850),
    click("server-select-prod-api", { flags: { "server-pick-prod-api": true } }),
    move("server-select-prod-admin", 700),
    click("server-select-prod-admin", { flags: { "server-pick-prod-admin": true } }),
    wait(700),

    move("server-group-action", 850, { chapter: "Group them as a server", note: "Grouping changes the presentation only. Credentials, ports, jump hosts and proxies stay independent." }),
    click("server-group-action", { panel: "server-group" }),
    wait(500),
    move("server-name", 650),
    click("server-name"),
    type("server-name", "Production API Server", { cps: 12 }),

    move("server-default-prod-api", 800, { chapter: "Choose the default account", note: "Connect uses the default account immediately; without one, SSHVault asks each time." }),
    click("server-default-prod-api", { selected: { serverDefault: "prod-api" } }),
    wait(700),

    move("server-group-save", 850, { chapter: "Keep both logins", note: "The server now contains deploy and admin connections, with every original setting preserved." }),
    click("server-group-save", { panel: null, flags: { serverGrouped: true } }),
    toast("Grouped 2 connections under Production API Server", 1700),
    move("server-row-production", 850),
    wait(1500),
  ],
};

export default def;
