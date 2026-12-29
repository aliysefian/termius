import type { TutorialDefinition } from "@/engine/types";
import { makeHelpers } from "./helpers";

const { click, highlight, move, set, type, wait } = makeHelpers(1.5);

const def: TutorialDefinition = {
  id: "network-tools",
  initial: { view: "hosts" },
  cursorStart: { x: 0.86, y: 0.86 },
  steps: [
    wait(700, { chapter: "Test a connection", note: "Network Diagnostics sits beside Tunnels." }),
    move("rail-tunnels", 800),
    click("rail-tunnels", { view: "network" }),
    move("net-host", 600),
    type("net-host", "example.com"),
    move("net-port", 500),
    type("net-port", "443"),
    move("net-run", 600),
    click("net-run", { flags: { tcp: true } }),
    highlight("net-tcp", 1700),
    set({ highlight: null }),

    move("net-tool-TLS", 700, { chapter: "Read a certificate", note: "Trust and expiry are reported separately." }),
    click("net-tool-TLS", { selected: { netTool: "TLS" } }),
    move("net-run", 600),
    click("net-run", { flags: { tls: true } }),
    highlight("net-tls", 2200),
    set({ highlight: null }),

    move("net-tab-Services", 800, { chapter: "Share a folder read-only", note: "A local file server listens on this computer only." }),
    click("net-tab-Services", { selected: { netTab: "Local Services" } }),
    move("svc-create", 600),
    click("svc-create", { flags: { svcForm: true } }),
    move("svc-folder", 500),
    type("svc-folder", "/home/demo/releases", { cps: 18 }),
    move("svc-save", 600),
    click("svc-save", { flags: { svcSaved: true } }),
    wait(700),

    move("svc-start", 700, { chapter: "Start and stop it", note: "Saving never starts a service. Locking the vault stops it." }),
    click("svc-start", { flags: { svcRunning: true } }),
    highlight("svc-row", 1800),
    set({ highlight: null }),
    move("svc-start", 500),
    click("svc-start", { flags: { svcRunning: false } }),
    wait(1200),
  ],
};

export default def;
