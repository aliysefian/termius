import type { TutorialDefinition } from "@/engine/types";
import { makeHelpers } from "./helpers";

const { click, highlight, move, set, type, wait } = makeHelpers(1.5);

const def: TutorialDefinition = {
  id: "runbooks",
  initial: { view: "hosts" },
  cursorStart: { x: 0.86, y: 0.86 },
  steps: [
    wait(800, { chapter: "Start from a template", note: "A template opens as your own copy." }),
    move("rail-runbooks", 800),
    click("rail-runbooks", { view: "runbooks" }),
    move("rb-templates", 700),
    click("rb-templates", { flags: { templates: true } }),
    move("rb-template", 700),
    click("rb-template", { flags: { loaded: true } }),
    highlight("rb-steps", 2500),
    set({ highlight: null }),

    move("rb-param", 700, { chapter: "Preview before running", note: "{{service|q}} quotes the value for the shell. A preview runs nothing." }),
    type("rb-param", "nginx"),
    move("rb-hosts", 600),
    click("rb-hosts", { flags: { hosts: true } }),
    move("rb-preview", 600),
    click("rb-preview", { flags: { preview: true } }),
    highlight("rb-plan", 2200),
    set({ highlight: null }),

    move("rb-run", 700, { chapter: "Confirm production", note: "Production hosts need the runbook's name typed." }),
    click("rb-run", { flags: { confirm: true } }),
    move("rb-typed", 600),
    type("rb-typed", "Restart a service"),
    move("rb-go", 600),

    click("rb-go", { flags: { done: true } }, { chapter: "Read the result", note: "Every run is kept in History on this computer." }),
    highlight("rb-result", 2600),
    set({ highlight: null }),
    wait(2500),
  ],
};

export default def;
