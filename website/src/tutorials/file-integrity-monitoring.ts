import type { TutorialDefinition } from "@/engine/types";
import { makeHelpers } from "./helpers";

const { click, highlight, move, progress, set, toast, wait } = makeHelpers(1.45);

const def: TutorialDefinition = {
  id: "file-integrity-monitoring",
  initial: { view: "hosts" },
  cursorStart: { x: 0.88, y: 0.86 },
  posterTime: 38000,
  steps: [
    wait(650, { chapter: "Open Monitoring", note: "Monitoring runs while SSHVault is open, unlocked and able to reach the target." }),
    move("rail-monitoring", 850),
    click("rail-monitoring", { view: "monitoring", selected: { monitorTab: "overview" } }),
    wait(850),

    move("monitor-tab-integrity", 850, { chapter: "Choose File Integrity", note: "File Integrity stores fingerprints and permissions, never the contents of configuration files." }),
    click("monitor-tab-integrity", { selected: { monitorTab: "integrity" } }),
    wait(700),
    move("fim-setup", 750),
    click("fim-setup", { panel: "fim-setup", selected: { fimTemplate: "ssh" } }),

    move("fim-template-ssh", 750, { chapter: "Build the baseline", note: "Templates select important paths. Here the SSH template watches sshd configuration and access files." }),
    click("fim-template-ssh", { selected: { fimTemplate: "ssh" } }),
    progress("fimScan", 1, 100, 1500),
    move("fim-approve", 750),
    click("fim-approve", { panel: null, flags: { fimBaseline: true } }),
    toast("Baseline approved for 14 files", 1500),
    wait(800),

    set({ flags: { fimChanged: true } }, { chapter: "Review a detected change", note: "A later scan finds that sshd_config no longer matches. SSHVault reports what changed, not who changed it." }),
    move("fim-change-row", 850),
    highlight("fim-change-row", 1300),
    wait(500),

    move("monitor-channels", 850, { chapter: "Send the alert", note: "The same alert can stay in the app or go through explicitly enabled Telegram, Bale and email channels." }),
    click("monitor-channels", { panel: "channels" }),
    move("channel-telegram", 700),
    click("channel-telegram", { flags: { "channel-telegram": true } }),
    move("channel-email", 700),
    click("channel-email", { flags: { "channel-email": true } }),
    move("channels-save", 700),
    click("channels-save", { panel: null }),
    toast("Alert channels saved", 1600),
    wait(1300),
  ],
};

export default def;
