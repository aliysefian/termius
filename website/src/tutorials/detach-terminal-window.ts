import type { TutorialDefinition } from "@/engine/types";
import { c } from "@/components/sim/ansi";
import { makeHelpers } from "./helpers";

const { click, highlight, move, out, run, wait } = makeHelpers(2.15);
const prompt = "demo@prod-api:~$ ";

const def: TutorialDefinition = {
  id: "detach-terminal-window",
  initial: {
    view: "terminal",
    flags: { "tab-prod-api": true, detachTutorial: true },
    selected: { tab: "prod-api" },
    terminals: { "prod-api": ["Welcome to Ubuntu 24.04 LTS", "", "Last login: Sun Nov 29 10:42:18 2026 from 198.51.100.9"] },
  },
  cursorStart: { x: 0.88, y: 0.84 },
  posterTime: 28000,
  steps: [
    wait(650, { chapter: "Start a long-running command", note: "The SSH shell lives in the backend, independently of the window that displays it." }),
    move("term-prod-api", 800),
    click("term-prod-api"),
    run("prod-api", prompt, "journalctl -u app -f"),
    out("prod-api", [c.g("Nov 29 10:43:01 app[2184]: ready on :8080"), "Nov 29 10:43:04 app[2184]: GET /health 200 3ms", "Nov 29 10:43:08 app[2184]: POST /v1/sync 202 41ms"], 850),
    wait(600),

    move("tab-menu-prod-api", 850, { chapter: "Open the tab menu", note: "Use the terminal tab menu and choose Open in New Window. The session is not reconnected." }),
    click("tab-menu-prod-api", { menu: "terminal-tab" }),
    wait(500),
    move("terminal-open-window", 750),

    click("terminal-open-window", { menu: null, flags: { detached: true } }, { chapter: "Move the live session", note: "Ownership moves only after the new window attaches. Recent output is replayed once, then live output continues." }),
    wait(700),
    highlight("detached-terminal", 1200),
    out("prod-api", ["Nov 29 10:43:12 app[2184]: GET /v1/hosts 200 18ms", "Nov 29 10:43:16 app[2184]: cache refresh complete"], 850),

    move("detached-terminal", 850, { chapter: "Keep working", note: "The same command is still running. Closing this detached window sends the terminal back to the main window." }),
    click("detached-terminal"),
    highlight("detached-terminal", 1000),
    wait(1500),
  ],
};

export default def;
