import type { TutorialDefinition } from "@/engine/types";
import { makeHelpers } from "./helpers";

const { click, highlight, move, set, wait } = makeHelpers(1.5);

const def: TutorialDefinition = {
  id: "containers",
  initial: { view: "hosts" },
  cursorStart: { x: 0.86, y: 0.86 },
  steps: [
    wait(900, { chapter: "Open a host", note: "Uses the Docker, Podman or nerdctl already there. Nothing is installed." }),
    move("rail-containers", 900),
    click("rail-containers", { view: "containers" }),
    move("ct-source", 800),
    click("ct-source", { flags: { picker: true } }),
    move("ct-host", 700),
    click("ct-host", { flags: { opened: true } }),
    wait(1200),

    move("ct-card-Unhealthy", 900, { chapter: "Spot the unhealthy one", note: "Unhealthy means the container's own health check says so." }),
    highlight("ct-card-Unhealthy", 1800),
    move("ct-row-worker", 900),
    highlight("ct-row-worker", 1800),
    set({ highlight: null }),
    wait(700),

    move("ct-logs-worker", 800, { chapter: "Read its logs", note: "The log is followed live, with search. Secret-looking text can be hidden." }),
    click("ct-logs-worker", { flags: { logs: true } }),
    highlight("ct-logs", 3000),
    set({ highlight: null }),
    wait(800),

    move("ct-restart", 900, { chapter: "Restart it", note: "On a production host you also type the host's name first." }),
    click("ct-restart", { flags: { restarted: true } }),
    highlight("ct-row-worker", 2500),
    set({ highlight: null }),
    wait(1800),
  ],
};

export default def;
