// The sudo offers: which pane shows one, that each is answered at most once, that late and foreign news changes
// nothing, and when the shortcut takes its key. The backend is a scripted stand-in.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SudoOffer } from "$lib/types";

const calls: [string, Record<string, unknown>][] = [];
let handler: ((e: { payload: unknown }) => void) | undefined;
let listens = 0;
let listenFails = false;
/** What `sudo_offer` and `sudo_fill` answer; a test replaces them to hold an answer back or to fail. */
let current: () => Promise<SudoOffer | null>;
let filled: () => Promise<void>;
let dismissed: () => Promise<void>;

vi.mock("@tauri-apps/api/core", () => ({
  Channel: class {},
  convertFileSrc: (p: string) => p,
  invoke: vi.fn(async (cmd: string, args: Record<string, unknown> = {}) => {
    calls.push([cmd, args]);
    if (cmd === "sudo_offer") return current();
    if (cmd === "sudo_fill") return filled();
    if (cmd === "sudo_dismiss") return dismissed();
    return null;
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  emit: vi.fn(),
  listen: vi.fn(async (name: string, h: (e: { payload: unknown }) => void) => {
    if (name !== "sudo:offer") return () => {};
    listens++;
    if (listenFails) throw new Error("no events");
    handler = h;
    return () => (handler = undefined);
  }),
}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ label: "main" }) }));

const { sudofill, shortUser, SETTLE_MS } = await import("$lib/stores/sudofill.svelte");
const { secrets } = await import("$lib/secrets.svelte");
const { ui } = await import("$lib/stores/ui.svelte");
const { ACTIONS, actionFor, comboFor } = await import("$lib/shortcuts");
const { settings } = await import("$lib/stores/settings.svelte");

const offer = (id: number, over: Partial<SudoOffer> = {}): SudoOffer => ({ id, user: "ali", login: "ali", repeat: false, ...over });
const announce = (pane_id: string, o: SudoOffer | null, window = "main") => handler!({ payload: { pane_id, window, offer: o } });
const count = (cmd: string) => calls.filter(([c]) => c === cmd).length;
const settle = () => new Promise((r) => setTimeout(r, 0));
/** A call that is out until the test lets it end. */
function held<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((a, b) => ([resolve, reject] = [a, b]));
  return { promise, resolve, reject };
}

/** Long after whatever came before, unless a test holds the clock still. */
let clock = 0;
let tick = 10_000;
vi.spyOn(performance, "now").mockImplementation(() => (clock += tick));

beforeEach(async () => {
  tick = 10_000;
  calls.length = 0;
  listens = 0;
  listenFails = false;
  current = async () => null;
  filled = async () => {};
  dismissed = async () => {};
  ui.toasts.length = 0;
  await sudofill.watch("p1");
});
afterEach(() => {
  sudofill.reset();
  vi.unstubAllGlobals();
});

describe("what a pane is offered", () => {
  it("shows the offer for its own pane, and takes it away again", () => {
    announce("p1", offer(1));
    expect(sudofill.offers.p1).toEqual(offer(1));
    expect(sudofill.offers.p2).toBeUndefined();
    announce("p1", null);
    expect(sudofill.offers.p1).toBeUndefined();
  });

  it("ignores an event addressed to another window, or to a pane it does not follow", () => {
    announce("p1", offer(1), "term-1");
    announce("p9", offer(2));
    expect(sudofill.offers).toEqual({});
  });

  it("listens once, however many panes are followed", async () => {
    await sudofill.watch("p2");
    await sudofill.watch("p3");
    expect(listens).toBe(1);
    announce("p2", offer(1));
    announce("p3", offer(1));
    expect(Object.keys(sudofill.offers)).toEqual(["p2", "p3"]);
  });

  it("tries to listen again if it could not", async () => {
    sudofill.reset();
    listens = 0;
    listenFails = true;
    await sudofill.watch("p1");
    listenFails = false;
    await sudofill.watch("p1");
    expect(listens).toBe(2);
    announce("p1", offer(1));
    expect(sudofill.offers.p1).toEqual(offer(1));
  });

  it("forgets the offer when the session ends and when the pane goes away", () => {
    announce("p1", offer(1));
    sudofill.clear("p1");
    expect(sudofill.offers.p1).toBeUndefined();
    announce("p1", offer(2));
    sudofill.close("p1");
    expect(sudofill.offers.p1).toBeUndefined();
    announce("p1", offer(3));
    expect(sudofill.offers.p1).toBeUndefined();
  });
});

describe("a window that takes a pane over", () => {
  it("asks what the pane has now", async () => {
    current = async () => offer(4, { user: null });
    await sudofill.sync("p1");
    expect(calls).toContainEqual(["sudo_offer", { paneId: "p1" }]);
    expect(sudofill.offers.p1).toEqual(offer(4, { user: null }));
  });

  it("does not let a late answer overwrite a newer event", async () => {
    const answer = held<SudoOffer | null>();
    current = () => answer.promise;
    const asked = sudofill.sync("p1");
    announce("p1", offer(2));
    answer.resolve(offer(1));
    await asked;
    expect(sudofill.offers.p1.id).toBe(2);
  });

  it("does not bring back an offer that ended while it asked", async () => {
    for (const end of [() => announce("p1", null), () => sudofill.clear("p1"), () => sudofill.close("p1")]) {
      await sudofill.watch("p1");
      const answer = held<SudoOffer | null>();
      current = () => answer.promise;
      const asked = sudofill.sync("p1");
      end();
      answer.resolve(offer(1));
      await asked;
      expect(sudofill.offers.p1).toBeUndefined();
    }
  });

  it("says nothing when the question fails", async () => {
    current = async () => Promise.reject({ code: "sudo_off", message: "off" });
    await sudofill.sync("p1");
    expect(sudofill.offers).toEqual({});
    expect(ui.toasts).toEqual([]);
  });
});

describe("filling", () => {
  it("sends the pane and offer only, once, and takes the pill away", async () => {
    const out = held<void>();
    filled = () => out.promise;
    announce("p1", offer(7));
    expect(sudofill.fill("p1")).toBe(true);
    expect(sudofill.filling.p1).toBe(7);
    // A second press while the call is out is swallowed, not sent.
    expect(sudofill.fill("p1")).toBe(true);
    out.resolve();
    await settle();
    expect(calls.filter(([c]) => c === "sudo_fill")).toEqual([["sudo_fill", { paneId: "p1", offerId: 7, masterPassword: null }]]);
    expect(sudofill.offers.p1).toBeUndefined();
    expect(sudofill.filling.p1).toBeUndefined();
    expect(sudofill.fill("p1")).toBe(false);
  });

  it("takes no click or key that was already on its way when the offer appeared", async () => {
    tick = 0;
    announce("p1", offer(1));
    clock += SETTLE_MS - 1;
    // The key is still taken: it must not be typed into the prompt either.
    expect(sudofill.fill("p1")).toBe(true);
    expect(sudofill.filling.p1).toBeUndefined();
    // Hearing of the same offer again does not start the wait over; a new one does.
    announce("p1", offer(1));
    clock += 1;
    announce("p1", offer(2));
    sudofill.fill("p1");
    expect(count("sudo_fill")).toBe(0);
    clock += SETTLE_MS;
    sudofill.fill("p1");
    await settle();
    expect(calls.filter(([c]) => c === "sudo_fill")).toEqual([["sudo_fill", { paneId: "p1", offerId: 2, masterPassword: null }]]);
  });

  it("shows the error and does not try again", async () => {
    filled = async () => Promise.reject({ code: "sudo_host_changed", message: "the host has changed" });
    announce("p1", offer(7));
    sudofill.fill("p1");
    await settle();
    expect(ui.toasts.map((t) => [t.kind, t.text])).toEqual([["error", "The sudo password was not filled: the host has changed"]]);
    expect(sudofill.offers.p1).toBeUndefined();
    // Not even when the same offer is announced again.
    announce("p1", offer(7));
    expect(sudofill.fill("p1")).toBe(false);
    expect(count("sudo_fill")).toBe(1);
  });

  it("keeps a newer offer that arrives while the call is out", async () => {
    const out = held<void>();
    filled = () => out.promise;
    announce("p1", offer(1));
    sudofill.fill("p1");
    announce("p1", null);
    announce("p1", offer(2, { repeat: true }));
    out.resolve();
    await settle();
    expect(sudofill.offers.p1).toEqual(offer(2, { repeat: true }));
    expect(sudofill.filling.p1).toBeUndefined();
  });

  it("starts counting afresh after a reconnect", async () => {
    announce("p1", offer(1));
    sudofill.fill("p1");
    await settle();
    sudofill.clear("p1");
    announce("p1", offer(1));
    expect(sudofill.offers.p1).toEqual(offer(1));
  });

  it("asks for the master password when the backend wants it, and again after a wrong one", async () => {
    const answers = [{ code: "reauth_required", message: "ask" }, { code: "wrong_password", message: "Wrong. 4 left." }];
    filled = async () => {
      const e = answers.shift();
      if (e) throw e;
    };
    announce("p1", offer(7));
    sudofill.fill("p1");
    await settle();
    expect(secrets.prompt?.reason).toContain("ali's sudo password");
    expect(secrets.prompt?.error).toBeNull();
    // Pressing again while it is asked for sends nothing more.
    expect(sudofill.fill("p1")).toBe(true);
    secrets.submit("nope");
    await settle();
    expect(secrets.prompt?.error).toBe("Wrong. 4 left.");
    secrets.submit("right");
    await settle();
    expect(calls.filter(([c]) => c === "sudo_fill").map(([, a]) => a.masterPassword)).toEqual([null, "nope", "right"]);
    expect(secrets.prompt).toBeNull();
    expect(sudofill.offers.p1).toBeUndefined();
    expect(ui.toasts).toEqual([]);
  });

  it("keeps the offer when the master password is not given", async () => {
    filled = async () => Promise.reject({ code: "reauth_required", message: "ask" });
    announce("p1", offer(7));
    sudofill.fill("p1");
    await settle();
    secrets.cancel();
    await settle();
    expect(sudofill.offers.p1).toEqual(offer(7));
    expect(sudofill.filling.p1).toBeUndefined();
    expect(ui.toasts).toEqual([]);
    filled = async () => {};
    sudofill.fill("p1");
    await settle();
    expect(sudofill.offers.p1).toBeUndefined();
  });

  it("closes the question when the offer has gone meanwhile", async () => {
    const answers = [{ code: "reauth_required", message: "ask" }, { code: "sudo_offer_gone", message: "gone" }];
    filled = async () => Promise.reject(answers.shift());
    announce("p1", offer(7));
    sudofill.fill("p1");
    await settle();
    announce("p1", null);
    secrets.submit("right");
    await settle();
    expect(secrets.prompt).toBeNull();
    expect(ui.toasts.map((t) => t.text)).toEqual(["The sudo password was not filled: gone"]);
  });

  it("has nothing to do without an offer", () => {
    expect(sudofill.fill("p1")).toBe(false);
    expect(sudofill.fill("p9")).toBe(false);
    expect(count("sudo_fill")).toBe(0);
  });

  it("dismisses without sending anything, quietly if that fails", async () => {
    dismissed = async () => Promise.reject(new Error("gone"));
    announce("p1", offer(3));
    sudofill.dismiss("p1");
    await settle();
    expect(calls).toContainEqual(["sudo_dismiss", { paneId: "p1", offerId: 3 }]);
    expect(sudofill.offers.p1).toBeUndefined();
    expect(sudofill.fill("p1")).toBe(false);
    expect(count("sudo_fill")).toBe(0);
    expect(ui.toasts).toEqual([]);
  });
});

describe("the user name from the server", () => {
  it("is cut to a sensible length and cannot reorder the text", () => {
    expect(shortUser("ali")).toBe("ali");
    expect(shortUser("a\u202eli\u0007\u200b")).toBe("ali");
    expect(shortUser("x".repeat(500))).toBe(`${"x".repeat(32)}…`);
  });
});

describe("the shortcut", () => {
  const action = ACTIONS.find((a) => a.id === "sudo-fill")!;
  const key = (over: Partial<KeyboardEvent> = {}) => ({ code: "KeyY", ctrlKey: true, shiftKey: true, altKey: false, metaKey: false, repeat: false, ...over }) as KeyboardEvent;
  /** The keyboard in the terminal of `paneId`; null for a terminal that cannot have an offer, or somewhere else. */
  const focus = (paneId: string | null, terminal = true) =>
    vi.stubGlobal("document", {
      activeElement: {
        classList: { contains: (c: string) => terminal && c === "xterm-helper-textarea" },
        closest: () => (paneId ? { dataset: { sudoPane: paneId } } : null),
      },
    });

  it("has a default of its own that is not plain Enter or a plain Ctrl key", () => {
    expect(action.combo).toBe("Ctrl+Shift+Y");
    expect(ACTIONS.filter((a) => comboFor(a) === action.combo)).toEqual([action]);
    expect(comboFor(action)).toBe(action.combo);
    expect(settings.prefs.keybindings[action.id]).toBeUndefined();
  });

  it("fills the offer of the pane with the keyboard, and only that one", async () => {
    await sudofill.watch("p2");
    announce("p1", offer(1));
    announce("p2", offer(2));
    focus("p2");
    expect(action.run(key())).toBe(true);
    await settle();
    expect(calls.filter(([c]) => c === "sudo_fill")).toEqual([["sudo_fill", { paneId: "p2", offerId: 2, masterPassword: null }]]);
    expect(sudofill.offers.p1).toBeDefined();
  });

  it("leaves the key alone when there is nothing to fill", () => {
    focus("p1");
    expect(action.run(key())).toBe(false);
    announce("p1", offer(1));
    focus(null);
    expect(action.run(key())).toBe(false);
    focus("p1", false);
    expect(action.run(key())).toBe(false);
    expect(count("sudo_fill")).toBe(0);
  });

  it("never fills on plain Enter, even when rebound to it", () => {
    announce("p1", offer(1));
    focus("p1");
    expect(action.run(key({ code: "Enter", ctrlKey: false, shiftKey: false }))).toBe(false);
    expect(action.run(key({ code: "NumpadEnter", ctrlKey: false, shiftKey: false }))).toBe(false);
    expect(count("sudo_fill")).toBe(0);
  });

  it("gives way to another action that was moved to its keys", () => {
    expect(actionFor("Ctrl+Shift+Y")).toBe(action);
    settings.prefs.keybindings.lock = "Ctrl+Shift+Y";
    expect(actionFor("Ctrl+Shift+Y")?.id).toBe("lock");
    delete settings.prefs.keybindings.lock;
  });

  it("does not answer the next prompt while it is held down", () => {
    announce("p1", offer(2, { repeat: true }));
    focus("p1");
    expect(action.run(key({ repeat: true }))).toBe(true);
    expect(count("sudo_fill")).toBe(0);
  });
});
