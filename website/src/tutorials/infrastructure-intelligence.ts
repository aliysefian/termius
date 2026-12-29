import type { TutorialDefinition } from "@/engine/types";
import { makeHelpers } from "./helpers";

const { click, highlight, move, set, type, wait } = makeHelpers(1.5);

const def: TutorialDefinition = {
  id: "infrastructure-intelligence",
  initial: { view: "hosts" },
  cursorStart: { x: 0.86, y: 0.86 },
  posterTime: 33000,
  steps: [
    wait(600, { chapter: "Check your hosts", note: "Insights reads only the hosts you choose, and needs no AI." }),
    move("rail-intelligence", 800),
    click("rail-intelligence", { view: "intelligence" }),
    move("intel-host-web", 700),
    click("intel-host-web", { flags: { picked: true } }),
    move("intel-check", 700),
    click("intel-check", { flags: { checked: true } }),
    wait(700),

    highlight("intel-finding", 1300),
    set({ highlight: "intel-finding" }, { chapter: "Read the findings", note: "Fixed rules flag the full disk and say what to look at next." }),
    wait(1700),
    set({ highlight: null }),

    move("intel-tab-Privacy", 700, { chapter: "Switch on AI and add a provider", note: "AI is off until you switch it on. A gateway counts as external." }),
    click("intel-tab-Privacy", { selected: { intelTab: "Privacy" } }),
    move("intel-enable-ai", 600),
    click("intel-enable-ai", { flags: { ai: true } }),
    move("intel-enable-external", 500),
    click("intel-enable-external", { flags: { external: true } }),
    move("intel-tab-Providers", 600),
    click("intel-tab-Providers", { selected: { intelTab: "Providers" } }),
    move("intel-url", 500),
    type("intel-url", "https://sub2api.example.com", { cps: 24 }),
    move("intel-key", 400),
    type("intel-key", "demo-key-not-real", { cps: 24 }),
    move("intel-model", 400),
    type("intel-model", "demo-model"),
    move("intel-save", 500),
    click("intel-save"),

    move("intel-tab-Assistant", 700, { chapter: "Review what would be sent", note: "Hosts travel as random references. No names or addresses, and under Strict no figures." }),
    click("intel-tab-Assistant", { selected: { intelTab: "AI Assistant" } }),
    move("intel-review", 700),
    click("intel-review", { flags: { preview: true } }),
    highlight("intel-preview", 2200),

    set({ highlight: null }, { chapter: "Approve and read the answer", note: "Your host names are put back on this computer. The model cannot run anything." }),
    move("intel-send", 800),
    click("intel-send", { flags: { answer: true } }),
    highlight("intel-answer", 1500),
    set({ highlight: null }),
    wait(1200),
  ],
};

export default def;
