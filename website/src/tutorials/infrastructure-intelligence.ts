import type { TutorialDefinition } from "@/engine/types";
import { makeHelpers } from "./helpers";

const { click, highlight, move, set, wait } = makeHelpers(1.5);

const def: TutorialDefinition = {
  id: "infrastructure-intelligence",
  initial: { view: "hosts" },
  cursorStart: { x: 0.86, y: 0.86 },
  posterTime: 14000,
  steps: [
    wait(1000, { chapter: "Choose the hosts", note: "Insights reads only the hosts you choose." }),
    move("rail-intelligence", 900),
    click("rail-intelligence", { view: "intelligence" }),
    wait(700),
    move("intel-host-web", 900),
    click("intel-host-web", { flags: { picked: true } }),
    wait(900),

    move("intel-check", 900, { chapter: "Check them", note: "Fixed read-only commands over SSH. The results stay on this computer." }),
    click("intel-check", { flags: { checked: true } }),
    wait(2800),

    highlight("intel-finding", 2200),
    set({ highlight: "intel-finding" }, { chapter: "Read the findings", note: "Fixed rules flag the full disk and say what to look at next." }),
    wait(4000),
    set({ highlight: null }),

    move("intel-tab-Privacy", 900, { chapter: "Choose what is kept", note: "Saved checks are encrypted with your vault key." }),
    click("intel-tab-Privacy", { selected: { intelTab: "Privacy" } }),
    wait(700),
    move("intel-history", 800),
    highlight("intel-history", 2000),
    set({ highlight: null }),
    wait(2500),
  ],
};

export default def;
