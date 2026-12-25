import type { TutorialDefinition } from "@/engine/types";
import { makeHelpers } from "./helpers";

const { click, highlight, move, set, wait } = makeHelpers(1.5);

const def: TutorialDefinition = {
  id: "mcp-client",
  initial: { view: "intelligence", flags: { ai: true, external: true }, selected: { intelTab: "Overview" } },
  cursorStart: { x: 0.86, y: 0.86 },
  steps: [
    wait(1000, { chapter: "Switch MCP on", note: "Linux only. It needs AI and external AI enabled." }),
    move("intel-tab-MCP", 900),
    click("intel-tab-MCP", { selected: { intelTab: "MCP" } }),
    move("mcp-enable", 800),
    click("mcp-enable", { flags: { mcp: true } }),
    wait(900),

    highlight("mcp-config", 3000),
    set({ highlight: null }, { chapter: "Copy the configuration", note: "Paste it into your AI program. It holds no password or token." }),
    move("mcp-config", 900),
    wait(2200),

    set({ flags: { asking: true } }, { chapter: "Choose what it may read", note: "Nothing is ticked for you, and no tool answers until you approve." }),
    wait(800),
    move("mcp-health", 800),
    click("mcp-health", { flags: { permHealth: true } }),
    move("mcp-host", 700),
    click("mcp-host", { flags: { permHost: true } }),
    move("mcp-approve", 800),
    click("mcp-approve", { flags: { approved: true } }),

    highlight("mcp-session", 2500),
    set({ highlight: null }, { chapter: "Revoke it", note: "Locking the vault or switching AI off also ends every session." }),
    move("mcp-revoke", 900),
    click("mcp-revoke", { flags: { revoked: true } }),
    wait(2200),
  ],
};

export default def;
