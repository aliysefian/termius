import type { TutorialDefinition } from "@/engine/types";
import { makeHelpers } from "./helpers";

const { click, highlight, move, set, type, wait } = makeHelpers(1.5);

const def: TutorialDefinition = {
  id: "databases",
  initial: { view: "hosts" },
  cursorStart: { x: 0.86, y: 0.86 },
  steps: [
    wait(700, { chapter: "Add a connection", note: "The password is stored encrypted in the vault." }),
    move("rail-databases", 800),
    click("rail-databases", { view: "databases" }),
    move("db-add", 600),
    click("db-add", { flags: { dbForm: true } }),
    move("db-name", 500),
    type("db-name", "shop-prod"),

    move("db-via", 700, { chapter: "Reach it through an SSH host", note: "The database port never has to be open to your computer." }),
    click("db-via", { fields: { "db-via": "db-prod" } }),
    move("db-server", 500),
    type("db-server", "127.0.0.1:5432"),
    move("db-pass", 500),
    type("db-pass", "demo-only"),
    move("db-test", 600),
    click("db-test", { flags: { dbTested: true } }),
    wait(900),
    move("db-save", 500),
    click("db-save", { flags: { dbSaved: true } }),

    move("db-conn", 700, { chapter: "Open it and browse", note: "Nothing is read until you open it. Row counts marked with ≈ are estimates." }),
    click("db-conn", { flags: { dbOpen: true } }),
    highlight("db-table", 1800),
    set({ highlight: null }),

    move("db-sql", 700, { chapter: "Run a query", note: "Ctrl+Enter runs the statement the cursor is in." }),
    type("db-sql", "SELECT id, status, total FROM orders", { cps: 22 }),
    move("db-run", 600),
    click("db-run", { flags: { dbResult: true } }),
    highlight("db-result", 2000),
    set({ highlight: null }),
    wait(2000),
  ],
};

export default def;
