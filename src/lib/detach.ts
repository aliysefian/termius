// Moving a terminal to another SSHVault window. The SSH session lives in the backend and does not know about windows;
// what moves is the view of it: the window that gets the terminal is sent the output so far and the right to type. The
// backend keeps the rules (one owner, one move at a time, nothing changes hands until the new window has it), so this
// is only the calls, the events, and the question of which terminals this can be done for.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { SessionStatus } from "./ssh";
import type { Pane, Tab } from "./stores/ui.svelte";
import type { Host } from "./types";

export const MAIN_WINDOW = "main";
export const isDetachedLabel = (label: string) => label.startsWith("term-");

export interface Attached {
  total: number;
  replayed: number;
  truncated: boolean;
  alt_screen: boolean;
  status: SessionStatus | null;
}
export interface Incoming {
  pane_id: string;
  info: { title: string; pane: Pane } | null;
  /** The window the backend addressed this to. */
  window?: string;
}

/**
 * Run `handler` only for events addressed to this window. Tauri delivers a `listen()` handler every event of that name
 * whichever window it was sent to, so without this a detached window acts on the main window's notices: it released
 * its own terminal when the backend told the main window one had left, and closed itself.
 */
export function forMe<T extends { window?: string }>(handler: (e: T) => void, me: () => string = () => getCurrentWindow().label) {
  return (e: T) => {
    if (e.window === me()) handler(e);
  };
}
export interface WindowInfo {
  label: string;
  title: string;
}

/** Why this tab cannot be moved, or null when it can. */
export function whyNotDetachable(tab: Tab, host: Host | undefined, controlMode: boolean): string | null {
  if (tab.panes.length !== 1) return "A tab with split panes can't be moved yet. Close the extra panes first.";
  const pane = tab.panes[0];
  if (pane.target.kind === "local") return "A shell on this computer isn't moved between windows yet.";
  if (pane.target.kind === "telnet" || pane.target.kind === "serial") return "A Telnet or serial console isn't moved between windows yet.";
  if (pane.target.kind === "host") {
    const protocol = host?.protocol ?? "ssh";
    if (protocol !== "ssh") return "Only SSH terminals can be moved between windows.";
    if (host?.mosh) return "A Mosh terminal runs on this computer and can't be moved.";
  }
  if (controlMode) return "A tmux session shown natively (control mode) can't be moved. Detach it in tmux first, or use a normal tmux attach.";
  return null;
}

export const terminals = {
  /** Move to `to` (a window label), or to a new window when `to` is null. The terminal stays here until the other window has it. */
  move: (paneId: string, to: string | null, title: string, pane: Pane) => invoke<{ to: string }>("terminal_move", { paneId, to, title, info: JSON.parse(JSON.stringify(pane)) }),
  incoming: () => invoke<Incoming[]>("terminal_incoming"),
  /** Take the terminal in this window: its output so far, then new output, arrives on `onData`. */
  attach(paneId: string, onData: (bytes: Uint8Array) => void): Promise<Attached> {
    const channel = new Channel<ArrayBuffer | number[]>((msg) => onData(msg instanceof ArrayBuffer ? new Uint8Array(msg) : Uint8Array.from(msg)));
    return invoke<Attached>("terminal_attach", { paneId, onData: channel });
  },
  abort: (paneId: string, reason: string) => invoke<void>("terminal_abort", { paneId, reason }),
  windows: () => invoke<WindowInfo[]>("terminal_windows"),
  detachedCount: () => invoke<number>("terminal_detached_count"),
  onIncoming: (h: (i: Incoming) => void): Promise<UnlistenFn> => listen<Incoming>("terminal:incoming", (e) => forMe(h)(e.payload)),
  /** The terminal now belongs to another window: this one lets go of it, without ending the session. */
  onMoved: (h: (e: { pane_id: string; to: string; window?: string }) => void): Promise<UnlistenFn> => listen<{ pane_id: string; to: string; window?: string }>("terminal:moved", (e) => forMe(h)(e.payload)),
  onMoveFailed: (h: (e: { pane_id: string; reason: string; window?: string }) => void): Promise<UnlistenFn> => listen<{ pane_id: string; reason: string; window?: string }>("terminal:move-failed", (e) => forMe(h)(e.payload)),
};
