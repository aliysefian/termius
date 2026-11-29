import type { TutorialDefinition } from "@/engine/types";
import { makeHelpers } from "./helpers";

const { click, highlight, move, set, wait } = makeHelpers(1.9);

const def: TutorialDefinition = {
  id: "infrastructure-explorer",
  initial: { view: "hosts" },
  cursorStart: { x: 0.86, y: 0.86 },
  posterTime: 28000,
  steps: [
    wait(700, { chapter: "Open Infrastructure Explorer", note: "Infra combines hosts, containers, services and tmux sessions without installing an agent." }),
    move("rail-infra", 850),
    click("rail-infra", { view: "infra", selected: { resource: "api" } }),
    wait(900),

    move("infra-host-prod", 800, { chapter: "Browse the inventory", note: "Open a host to see only resources SSHVault could discover and verify." }),
    click("infra-host-prod"),
    move("infra-resource-api", 750),
    click("infra-resource-api", { selected: { resource: "api" } }),
    wait(700),
    move("infra-resource-deploy", 750),
    click("infra-resource-deploy", { selected: { resource: "deploy" } }),
    wait(900),

    move("infra-resource-nginx", 800, { chapter: "Inspect a resource", note: "The inspector shows status and the owning view without inventing relationships." }),
    click("infra-resource-nginx", { selected: { resource: "nginx" } }),
    highlight("infra-process-nginx", 1100),
    wait(500),

    move("infra-investigate", 850, { chapter: "Investigate the process", note: "Why is this running? reads the parent chain and service ownership over SSH, read-only." }),
    click("infra-investigate", { panel: "why-running" }),
    wait(600),
    highlight("why-chain", 1200),

    move("why-unit", 850, { chapter: "Find the owning service", note: "The process belongs to nginx.service and listens on port 443. Missing data is shown as unavailable, never guessed." }),
    highlight("why-unit", 1200),
    set({ highlight: null }),
    wait(1400),
  ],
};

export default def;
