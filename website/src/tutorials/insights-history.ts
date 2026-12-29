import type { TutorialDefinition } from "@/engine/types";
import { makeHelpers } from "./helpers";

const { click, highlight, move, set, wait } = makeHelpers(1.5);

const def: TutorialDefinition = {
  id: "insights-history",
  initial: { view: "intelligence", flags: { picked: true, checked: true } },
  cursorStart: { x: 0.86, y: 0.86 },
  steps: [
    wait(1200, { chapter: "Check in the background", note: "Off by default, and only while SSHVault is open and unlocked." }),
    move("intel-background", 900),
    click("intel-background", { flags: { background: true } }),
    highlight("intel-background", 1800),
    set({ highlight: null }),
    wait(700),

    move("intel-tab-Timeline", 900, { chapter: "Read the timeline", note: "Saved checks are encrypted with your vault key." }),
    click("intel-tab-Timeline", { selected: { intelTab: "Timeline" } }),
    highlight("intel-events", 3000),
    set({ highlight: null }),
    wait(600),

    move("intel-compare", 800, { chapter: "Compare two checks", note: "See what moved since yesterday." }),
    click("intel-compare", { flags: { compared: true } }),
    highlight("intel-comparison", 3000),
    set({ highlight: null }),
    wait(600),

    move("intel-tab-Overview", 800, { chapter: "See it on the map", note: "Health colours, and what is reached through a host by your saved jump hosts." }),
    click("intel-tab-Overview", { selected: { intelTab: "Overview" } }),
    move("intel-map", 800),
    click("intel-map", { view: "topology" }),
    move("topo-bastion", 900),
    click("topo-bastion", { flags: { chosen: true } }),
    highlight("topo-details", 2800),
    set({ highlight: null }),
    wait(1000),
  ],
};

export default def;
