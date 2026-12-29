// Ephemeral UI state: which sidebar view is active, open tabs, modals.
import { MAX_PANES, grid, layoutRects, leaf, paneIds, remove, setRatio, split, type LayoutNode } from "$lib/layout";
import { toggleFocus } from "$lib/docklayout";
import * as api from "$lib/api";
import { ask, askRemember } from "$lib/dialogs.svelte";
import { fingerprint, renderCommand } from "$lib/commandhost";
import { settings } from "$lib/stores/settings.svelte";
import type { AdhocTarget, SessionStatus } from "$lib/ssh";
import { errorMessage, type ForwardRule, type SerialConfig, type Uuid } from "$lib/types";
import { vaultStore } from "$lib/stores/vault.svelte";
import { releasePane } from "$lib/terminalio";

export type View =
  | "dashboard"
  | "hosts"
  | "favorites"
  | "groups"
  | "keys"
  | "keychain"
  | "forwarding"
  | "snippets"
  | "knownhosts"
  | "sftp"
  | "vault"
  | "security-review"
  | "fleet"
  | "fleetlist"
  | "topology"
  | "infra"
  | "intelligence"
  | "ops"
  | "tmux"
  | "monitoring"
  | "runbooks"
  | "kubernetes"
  | "databases"
  | "containers"
  | "settings"
  | "changelog";

/** Which tool is open on the Tools page (the page the side rail calls Tunnels). */
export type ToolsTab = "tunnels" | "diagnostics" | "services";

/** Views that fill the window instead of sitting beside the terminals. */
export const PAGE_VIEWS: View[] = ["dashboard", "groups", "keys", "knownhosts", "vault", "security-review", "fleet", "infra", "intelligence", "topology", "ops", "tmux", "monitoring", "runbooks", "databases", "containers", "kubernetes", "settings", "changelog", "forwarding"];

/** What a pane connects to: a saved host, or an unsaved quick connection. */
export type PaneTarget =
  | { kind: "host"; hostId: Uuid; /** Typed into the shell once connected, after the host's own startup command. */ command?: string }
  | { kind: "adhoc"; adhoc: AdhocTarget }
  | { kind: "telnet"; host: string; port: number }
  | { kind: "serial"; config: SerialConfig }
  | { kind: "local"; /** Typed into the shell once it starts. */ command?: string; /** A detected shell to run instead of the default. */ shellId?: string };

export interface Pane {
  id: string;
  target: PaneTarget;
  /** The terminal already has a session (it was moved here from another window): take it over instead of connecting. */
  attach?: boolean;
}

export interface Tab {
  id: string;
  title: string;
  /** Set when the user renames the tab; wins over `title`. */
  customTitle?: string;
  /** Every pane in the tab, flat and stable (see lib/layout.ts). */
  panes: Pane[];
  /** How the panes are arranged. */
  layout: LayoutNode;
  /** Typing in one pane goes to every pane in the tab. */
  syncInput?: boolean;
  activePaneId: string;
  /** One pane shown full size; the others stay connected underneath. */
  zoomedPaneId?: string;
}

/** Live per-pane info, written by TerminalPane and read by tabs and palette. */
export interface PaneInfo {
  status: SessionStatus["kind"];
  /** Window title set by the remote shell (OSC 0/2), if any. */
  remoteTitle?: string;
  /** Path of the session log being written, if recording. */
  recording?: string;
  /** Remote working directory, when the shell reports it (OSC 7). */
  cwd?: string;
  /** The remote program (tmux, vim, htop…) asked for mouse events. */
  mouseTracked?: boolean;
  /** Mouse selects text even while the program wants the mouse. */
  selectMode?: boolean;
  /** A command is running (shell integration saw its start but not its end). */
  running?: boolean;
  /** Terminal size in character cells, kept live by the pane's onResize. */
  cols?: number;
  rows?: number;
  /** Output arrived while this pane wasn't the one on screen. */
  unread?: boolean;
  /** The terminal bell rang while this pane wasn't the one on screen. */
  bell?: boolean;
  /** Bumped to ask this specific pane to reconnect, from outside it. */
  reconnectRequest?: number;
}

export type Modal =
  | { kind: "host"; id: Uuid | null; group?: string }
  | { kind: "identity"; id: Uuid | null }
  | { kind: "snippet"; id: Uuid | null }
  | { kind: "forward"; id: Uuid | null; /** A tunnel to copy from (Duplicate): the dialog opens on its settings. */ template?: ForwardRule }
  | { kind: "monitor-target"; id: Uuid | null }
  | { kind: "port-scan"; id: Uuid }
  | { kind: "alert-rule"; id: Uuid | null }
  | { kind: "db-connection"; id: Uuid | null }
  | { kind: "db-export"; connId: Uuid; database: string; table: string }
  | { kind: "db-import"; connId: Uuid; database: string; table: string }
  | { kind: "container-pull"; sourceKey: string }
  | { kind: "container-prune"; sourceKey: string; what: "images" | "volumes" | "networks" }
  | { kind: "quick-connect"; initial?: string }
  | { kind: "import-ssh-config" }
  | { kind: "import-inventory"; source?: string }
  | { kind: "hosts-transfer"; tab?: "export" | "import" }
  | { kind: "snippet-vars"; command: string; names: string[]; opts: SnippetRunOpts }
  | { kind: "run-on-hosts"; command?: string }
  | { kind: "save-workspace" }
  | { kind: "shortcuts" }
  | { kind: "snippet-pack" }
  | { kind: "integration-install"; hostId: Uuid }
  | { kind: "terminal-search" }
  | { kind: "serial" }
  | { kind: "bulk-edit" }
  | { kind: "server-group"; ids?: Uuid[]; serverId?: Uuid }
  | { kind: "host-details"; id: Uuid }
  | { kind: "host-monitor"; id: Uuid }
  | { kind: "host-metrics"; id: Uuid }
  | { kind: "onboarding" }
  | null;

export interface ToastAction {
  label: string;
  run: () => void;
}

export interface Toast {
  id: number;
  kind: "info" | "error" | "warning";
  text: string;
  action?: ToastAction;
}

/** Toasts shown at once; older ones make room. */
export const MAX_TOASTS = 3;

/** A tab as saved in a workspace: what each pane connects to, never secrets. */
export interface WorkspaceTab {
  title: string;
  targets: PaneTarget[];
  syncInput?: boolean;
}

export interface SnippetRunOpts {
  execute: boolean;
  scope: "pane" | "tab";
  /** Characters to rub out before the text goes in, for a snippet that replaces what is typed. */
  erase?: number;
}

let counter = 0;
const nextId = (prefix: string) => `${prefix}-${++counter}-${Date.now().toString(36)}`;

export function adhocLabel(a: Omit<AdhocTarget, "password">) {
  return `${a.username}@${a.hostname}${a.port !== 22 ? `:${a.port}` : ""}`;
}

/** One colour per connection state, shared by the tab strip and the status bar. */
export const STATUS_DOT: Record<SessionStatus["kind"], string> = {
  connected: "bg-success",
  connecting: "bg-warning animate-pulse",
  error: "bg-danger",
  disconnected: "bg-fg-muted/50",
  new_host_key: "bg-warning animate-pulse",
  host_key_changed: "bg-danger",
};

/** What a pane's title/status-bar entry should say, given what it's connected to. */
export function paneLabel(target: PaneTarget): string {
  if (target.kind === "adhoc") return adhocLabel(target.adhoc);
  if (target.kind === "local") return "Local shell";
  if (target.kind === "telnet") return `telnet ${target.host}:${target.port}`;
  if (target.kind === "serial") return `${target.config.path} · ${target.config.baud}`;
  const h = vaultStore.hostById.get(target.hostId)?.data;
  return h ? `${h.label} · ${h.hostname}` : "host removed";
}

class UiStore {
  view = $state<View>("hosts");
  /** The tool shown on the Tools page; kept while you are in a terminal and back. */
  toolsTab = $state<ToolsTab>("tunnels");
  tabs = $state<Tab[]>([]);
  activeTabId = $state<string | null>(null);
  modal = $state<Modal>(null);
  /** The Config Time-Machine drawer: open on this host, and on this file if one is named. */
  configHistory = $state<{ hostId: Uuid; path?: string } | null>(null);
  paletteOpen = $state(false);
  search = $state("");
  collapsedGroups = $derived(new Set(settings.collapsedGroups));
  paneInfo = $state<Record<string, PaneInfo>>({});
  /** Bumped to ask the active pane to open its find bar. */
  findRequest = $state(0);

  activeTab = $derived(this.tabs.find((t) => t.id === this.activeTabId) ?? null);
  /** Mounted lazily on first visit, then kept alive so sessions survive view switches. */
  sftpVisited = $state(false);
  toasts = $state<Toast[]>([]);
  #toastTimers = new Map<number, ReturnType<typeof setTimeout>>();

  /**
   * Show a toast. Info toasts go away by themselves; errors stay until
   * dismissed, so a failure isn't missed while looking elsewhere.
   */
  notify(kind: "info" | "error" | "warning", text: string, action?: ToastAction, ms = kind === "error" ? 0 : action ? 8000 : 4000) {
    const id = ++counter;
    this.toasts.push({ id, kind, text, action });
    while (this.toasts.length > MAX_TOASTS) this.dismissToast(this.toasts[0].id);
    if (ms > 0) this.#toastTimers.set(id, setTimeout(() => this.dismissToast(id), ms));
  }

  dismissToast(id: number) {
    clearTimeout(this.#toastTimers.get(id));
    this.#toastTimers.delete(id);
    const i = this.toasts.findIndex((t) => t.id === id);
    if (i >= 0) this.toasts.splice(i, 1);
  }

  /** Run the toast's action (e.g. Undo) and dismiss it. */
  runToastAction(id: number) {
    const a = this.toasts.find((t) => t.id === id)?.action;
    this.dismissToast(id);
    a?.run();
  }

  /** Switch to the tab holding a pane and make it the active one. */
  showPane(paneId: string) {
    const tab = this.tabs.find((t) => t.panes.some((p) => p.id === paneId));
    if (!tab) return false;
    this.activeTabId = tab.id;
    tab.activePaneId = paneId;
    if (tab.zoomedPaneId && tab.zoomedPaneId !== paneId) tab.zoomedPaneId = undefined;
    return true;
  }

  /** Show one pane full size, or restore the split. */
  toggleZoom(tabId: string, paneId: string) {
    const tab = this.tabs.find((t) => t.id === tabId);
    if (!tab || tab.panes.length < 2) return;
    tab.zoomedPaneId = tab.zoomedPaneId === paneId ? undefined : paneId;
    tab.activePaneId = paneId;
  }

  toggleZoomActive() {
    const tab = this.activeTab;
    if (tab) this.toggleZoom(tab.id, tab.activePaneId);
  }

  /** Aggregate connection state for a tab's status dot. */
  tabStatus(tab: Tab): PaneInfo["status"] {
    const kinds = tab.panes.map((p) => this.paneInfo[p.id]?.status ?? "connecting");
    if (kinds.some((k) => k === "error" || k === "host_key_changed")) return "error";
    if (kinds.every((k) => k === "connected")) return "connected";
    if (kinds.some((k) => k === "connecting")) return "connecting";
    return "disconnected";
  }

  #openTab(target: PaneTarget, title: string) {
    const pane: Pane = { id: nextId("pane"), target };
    const tab: Tab = {
      id: nextId("tab"),
      title,
      panes: [pane],
      layout: leaf(pane.id),
      activePaneId: pane.id,
    };
    this.tabs.push(tab);
    this.activeTabId = tab.id;
    // Terminals live in the Hosts/Keychain/... layouts, not SFTP or Settings.
    if (this.view === "sftp" || PAGE_VIEWS.includes(this.view)) this.view = "hosts";
  }

  openTerminal(hostId: Uuid, title: string, command?: string) {
    // An FTP host has no terminal: its files open in the Files view.
    if (vaultStore.hostById.get(hostId)?.data?.protocol === "ftp") {
      this.openSftpAt(hostId, "");
      return;
    }
    const host = vaultStore.hostById.get(hostId)?.data;
    if (host?.hook_before || host?.hook_after) {
      void this.#openWithHooks(hostId, title, command);
      return;
    }
    this.#openHost(hostId, title, command);
  }

  #openHost(hostId: Uuid, title: string, command?: string) {
    if (vaultStore.hostById.get(hostId)?.data?.protocol === "command") {
      void this.#openCommandHost(hostId, title);
      return;
    }
    this.#openTab(command ? { kind: "host", hostId, command } : { kind: "host", hostId }, title);
  }

  /** A hook's command with this host's values in it, or why it can't be. */
  #hookCommand(hostId: Uuid, kind: "before" | "after") {
    const host = vaultStore.hostById.get(hostId)?.data;
    if (!host) return null;
    const identity = vaultStore.effectiveIdentity(host);
    const r = renderCommand((kind === "before" ? host.hook_before : host.hook_after) ?? "", {
      host: host.hostname,
      user: (identity && vaultStore.identityById.get(identity)?.data?.username) || "",
      id: host.source?.id ?? "",
    });
    return { host, rendered: r };
  }

  /** Whether the person has approved this exact hook command for this host (asking if not). */
  async #approvedHook(hostId: Uuid, kind: "before" | "after"): Promise<boolean> {
    const h = this.#hookCommand(hostId, kind);
    if (!h) return false;
    if (!h.rendered.ok) {
      this.notify("error", `${h.host.label}: the ${kind === "before" ? "before-connecting" : "after-closing"} command can't be used. ${h.rendered.error}`);
      return false;
    }
    const key = `hook:${kind}:${hostId}`;
    const print = fingerprint(h.rendered.command);
    if (settings.prefs.approvedCommands[key] === print || this.#approvedNow.has(`${key}:${print}`)) return true;
    const r = await askRemember(`Run this on this computer ${kind === "before" ? "before connecting to" : "after you close the tab of"} ${h.host.label}?\n\n${h.rendered.command}`, {
      title: kind === "before" ? "Run a command before connecting" : "Run a command after closing",
      confirm: "Run it",
      checkbox: "Don't ask again for this exact command",
    });
    if (!r.ok) return false;
    if (r.checked) settings.prefs.approvedCommands = { ...settings.prefs.approvedCommands, [key]: print };
    // Said yes now: the same command may run when the tab closes later in this session, even if "don't ask again" wasn't ticked.
    this.#approvedNow.add(`${key}:${print}`);
    return true;
  }

  /** Hook commands approved during this run of the app (kept in memory only). */
  #approvedNow = new Set<string>();

  async #openWithHooks(hostId: Uuid, title: string, command?: string) {
    const host = vaultStore.hostById.get(hostId)?.data;
    if (!host) return;
    if (host.hook_before) {
      if (!(await this.#approvedHook(hostId, "before"))) return;
      const h = this.#hookCommand(hostId, "before");
      if (h?.rendered.ok) {
        try {
          const out = await api.runHook(h.rendered.command, 30);
          if (out.timed_out || out.exit_code !== 0) {
            const why = out.timed_out ? "didn't finish in 30 seconds" : `exited with ${out.exit_code}`;
            if (!(await ask(`The command before connecting ${why}.\n\n${out.output.trim().slice(0, 600)}\n\nConnect anyway?`, { title: "Command failed", confirm: "Connect anyway", danger: true }))) return;
          }
        } catch (e) {
          this.notify("error", `${host.label}: ${errorMessage(e)}`);
          return;
        }
      }
    }
    // The command to run after closing is approved now, while the person is looking, not when the tab closes.
    if (host.hook_after) await this.#approvedHook(hostId, "after");
    this.#openHost(hostId, title, command);
  }

  /** The commands to run after a tab or pane closes: only ones already approved, never asking at that moment. */
  #afterClose(panes: Pane[]) {
    for (const p of panes) {
      if (p.target.kind !== "host") continue;
      const hostId = p.target.hostId;
      const h = this.#hookCommand(hostId, "after");
      if (!h?.host.hook_after || !h.rendered.ok) continue;
      const key = `hook:after:${hostId}`;
      const print = fingerprint(h.rendered.command);
      if (settings.prefs.approvedCommands[key] !== print && !this.#approvedNow.has(`${key}:${print}`)) continue;
      void api.runHook(h.rendered.command, 20).then((out) => {
        if (out.timed_out || out.exit_code !== 0) this.notify("error", `${h.host.label}: the command after closing ${out.timed_out ? "didn't finish" : `exited with ${out.exit_code}`}.`);
      }).catch((e) => this.notify("error", `${h.host.label}: ${errorMessage(e)}`));
    }
  }

  /** A host that connects by running a command here: shown to the person and approved before it runs. */
  async #openCommandHost(hostId: Uuid, title: string) {
    const host = vaultStore.hostById.get(hostId)?.data;
    if (!host) return;
    const identity = vaultStore.effectiveIdentity(host);
    const rendered = renderCommand(host.connect_command ?? "", {
      host: host.hostname,
      user: (identity && vaultStore.identityById.get(identity)?.data?.username) || "",
      id: host.source?.id ?? "",
    });
    if (!rendered.ok) {
      this.notify("error", `${host.label}: ${rendered.error}`);
      return;
    }
    const print = fingerprint(rendered.command);
    if (settings.prefs.approvedCommands[hostId] !== print) {
      const r = await askRemember(`Run this on this computer to connect to ${host.label}?\n\n${rendered.command}`, {
        title: "Run a command",
        confirm: "Run it",
        checkbox: "Don't ask again for this exact command",
      });
      if (!r.ok) return;
      if (r.checked) settings.prefs.approvedCommands = { ...settings.prefs.approvedCommands, [hostId]: print };
    }
    this.openLocal(rendered.command, title);
  }

  /** Hosts ticked in the tree for bulk actions (Ctrl/Shift+click). */
  selectedHosts = $state<Set<Uuid>>(new Set());

  toggleHostSelected(id: Uuid) {
    const next = new Set(this.selectedHosts);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    this.selectedHosts = next;
  }

  /** Ask the SFTP view to connect to a host and show a directory. */
  sftpRequest = $state<{ hostId: Uuid; path: string; n: number } | null>(null);
  /** Read once by the Fleet view on open, to pre-select a group; not kept reactive after that. */
  fleetGroup = $state("");
  /** The guided tour is showing. */
  tour = $state(false);
  /** Typed into the Settings search box when the page opens (from the command palette). */
  settingsQuery = $state("");
  /** The host whose connection is being diagnosed in the slide-over, if any. */
  diagnoseHost = $state<Uuid | null>(null);
  openSftpAt(hostId: Uuid, path: string) {
    this.sftpRequest = { hostId, path, n: (this.sftpRequest?.n ?? 0) + 1 };
    this.sftpVisited = true;
    this.view = "sftp";
  }

  openLocal(command?: string, title = "Local", shellId?: string) {
    const target: PaneTarget = { kind: "local" };
    if (command) target.command = command;
    if (shellId) target.shellId = shellId;
    this.#openTab(target, title);
  }

  /**
   * Open several hosts at once: one tab each, or tiled in a single tab
   * (at most MAX_PANES) with synchronized input, like cluster SSH.
   */
  openMany(hosts: { id: Uuid; label: string }[], mode: "tabs" | "tiled", title = "Cluster") {
    if (mode === "tabs") {
      for (const h of hosts) this.openTerminal(h.id, h.label);
      return;
    }
    const picked = hosts.slice(0, MAX_PANES);
    const panes: Pane[] = picked.map((h) => ({ id: nextId("pane"), target: { kind: "host", hostId: h.id } }));
    const tab: Tab = {
      id: nextId("tab"),
      title,
      panes,
      layout: grid(panes.map((p) => p.id)),
      activePaneId: panes[0].id,
      syncInput: true,
    };
    this.tabs.push(tab);
    this.activeTabId = tab.id;
    if (this.view === "sftp" || PAGE_VIEWS.includes(this.view)) this.view = "hosts";
  }

  /** The open tabs as a workspace. Quick-connect passwords are never saved. */
  snapshotWorkspace(): WorkspaceTab[] {
    return this.tabs.map((t) => ({
      title: t.customTitle ?? t.title,
      syncInput: t.syncInput || undefined,
      targets: t.panes.map((p) => {
        const target = $state.snapshot(p.target) as PaneTarget;
        if (target.kind === "adhoc") {
          const { password: _omit, ...rest } = target.adhoc;
          return { kind: "adhoc", adhoc: rest } as PaneTarget;
        }
        return target;
      }),
    }));
  }

  /** Reopen a saved workspace's tabs next to the ones already open. */
  openWorkspace(tabs: WorkspaceTab[]) {
    for (const wt of tabs) {
      const targets = wt.targets.slice(0, MAX_PANES);
      if (!targets.length) continue;
      const panes: Pane[] = targets.map((target) => ({ id: nextId("pane"), target }));
      const tab: Tab = {
        id: nextId("tab"),
        title: wt.title,
        panes,
        layout: panes.length === 1 ? leaf(panes[0].id) : grid(panes.map((p) => p.id)),
        activePaneId: panes[0].id,
        syncInput: wt.syncInput,
      };
      this.tabs.push(tab);
      this.activeTabId = tab.id;
    }
    if (this.view === "sftp" || PAGE_VIEWS.includes(this.view)) this.view = "hosts";
  }

  openTelnet(host: string, port = 23) {
    this.#openTab({ kind: "telnet", host, port }, `telnet ${host}${port !== 23 ? `:${port}` : ""}`);
  }

  openSerial(config: SerialConfig) {
    this.#openTab({ kind: "serial", config }, `${config.path.split(/[\\/]/).pop()} ${config.baud}`);
  }

  /**
   * A terminal arrives from another window: show it in a tab of its own, taking over its session. Nothing connects.
   * Arriving twice (a repeated announcement) does not add a second tab.
   */
  adoptPane(pane: Pane, title: string) {
    if (this.tabs.some((t) => t.panes.some((p) => p.id === pane.id))) return;
    const tab: Tab = { id: nextId("tab"), title, panes: [{ ...pane, attach: true }], layout: leaf(pane.id), activePaneId: pane.id };
    this.tabs.push(tab);
    this.activeTabId = tab.id;
    if (this.view === "sftp" || PAGE_VIEWS.includes(this.view)) this.view = "hosts";
  }

  /**
   * The terminal now belongs to another window: take its tab away without ending the session (the backend owns that, and
   * the pane's component must not disconnect it as it goes).
   */
  releasePane(paneId: string) {
    const idx = this.tabs.findIndex((t) => t.panes.some((p) => p.id === paneId));
    if (idx < 0) return;
    const tab = this.tabs[idx];
    releasePane(paneId);
    delete this.paneInfo[paneId];
    this.tabs.splice(idx, 1);
    if (this.activeTabId === tab.id) this.activeTabId = this.tabs[Math.min(idx, this.tabs.length - 1)]?.id ?? null;
  }

  openAdhoc(adhoc: AdhocTarget) {
    this.#openTab({ kind: "adhoc", adhoc }, adhocLabel(adhoc));
  }

  /** Panes in these tabs that are connected, and how many are mid-command. */
  liveSessions(tabs: Tab[]): { connected: number; running: number } {
    let connected = 0;
    let running = 0;
    for (const t of tabs) {
      for (const p of t.panes) {
        const info = this.paneInfo[p.id];
        if (info?.status !== "connected") continue;
        connected++;
        if (info.running) running++;
      }
    }
    return { connected, running };
  }

  /**
   * Ask before dropping live sessions, unless the user turned that off.
   * `what` names what is being closed ("this tab", "the other 3 tabs").
   */
  async confirmClose(live: { connected: number; running: number }, what: string): Promise<boolean> {
    if (live.connected === 0 || !settings.prefs.confirmCloseSessions) return true;
    const sessions = live.connected === 1 ? "a connected session" : `${live.connected} connected sessions`;
    const running = live.running ? ` ${live.running === 1 ? "A command is" : `${live.running} commands are`} still running.` : "";
    const r = await askRemember(`Closing ${what} ends ${sessions}.${running}`, {
      title: "Close and disconnect?",
      confirm: "Close",
      danger: live.running > 0,
      checkbox: "Don't ask again",
    });
    if (r.ok && r.checked) settings.prefs.confirmCloseSessions = false;
    return r.ok;
  }

  async requestCloseTab(id: string) {
    const tab = this.tabs.find((t) => t.id === id);
    if (!tab) return;
    if (await this.confirmClose(this.liveSessions([tab]), "this tab")) this.closeTab(id);
  }

  async requestCloseOtherTabs(keepId: string) {
    const others = this.tabs.filter((t) => t.id !== keepId);
    if (others.length === 0) return;
    if (await this.confirmClose(this.liveSessions(others), others.length === 1 ? "the other tab" : `the other ${others.length} tabs`)) this.closeOtherTabs(keepId);
  }

  async requestClosePane(tabId: string, paneId: string) {
    const tab = this.tabs.find((t) => t.id === tabId);
    const pane = tab?.panes.find((p) => p.id === paneId);
    if (!tab || !pane) return;
    const only = tab.panes.length === 1;
    if (await this.confirmClose(this.liveSessions([{ ...tab, panes: [pane] }]), only ? "this tab" : "this pane")) this.closePane(tabId, paneId);
  }

  closeTab(id: string) {
    const idx = this.tabs.findIndex((t) => t.id === id);
    if (idx < 0) return;
    for (const p of this.tabs[idx].panes) delete this.paneInfo[p.id];
    this.#afterClose(this.tabs[idx].panes);
    this.tabs.splice(idx, 1);
    if (this.activeTabId === id) {
      this.activeTabId = this.tabs[Math.min(idx, this.tabs.length - 1)]?.id ?? null;
    }
  }

  closeOtherTabs(keepId: string) {
    for (const t of [...this.tabs]) if (t.id !== keepId) this.closeTab(t.id);
    this.activeTabId = keepId;
  }

  duplicateTab(id: string) {
    const tab = this.tabs.find((t) => t.id === id);
    if (!tab) return;
    const source = tab.panes.find((p) => p.id === tab.activePaneId) ?? tab.panes[0];
    this.duplicatePane(id, source.id);
  }

  /** Opens one pane's target in a new tab, whether or not it's the tab's active pane. */
  duplicatePane(tabId: string, paneId: string) {
    const tab = this.tabs.find((t) => t.id === tabId);
    const pane = tab?.panes.find((p) => p.id === paneId);
    if (!tab || !pane) return;
    this.#openTab(structuredClone($state.snapshot(pane.target)) as PaneTarget, tab.customTitle ?? tab.title);
  }

  /** Asks a specific pane to reconnect, even if it isn't the active one. */
  requestReconnect(paneId: string) {
    const info = this.paneInfo[paneId];
    this.paneInfo[paneId] = { ...(info ?? { status: "disconnected" }), reconnectRequest: (info?.reconnectRequest ?? 0) + 1 };
  }

  renameTab(id: string, title: string) {
    const tab = this.tabs.find((t) => t.id === id);
    if (tab) tab.customTitle = title.trim() || undefined;
  }

  cycleTab(delta: number) {
    if (this.tabs.length < 2) return;
    const idx = this.tabs.findIndex((t) => t.id === this.activeTabId);
    this.activeTabId = this.tabs[(idx + delta + this.tabs.length) % this.tabs.length].id;
  }

  selectTab(index: number) {
    const t = this.tabs[index];
    if (t) this.activeTabId = t.id;
  }

  /**
   * Split the active pane, opening the same target in the new pane.
   * "vertical" puts the new pane to the right, "horizontal" below.
   */
  splitActive(direction: "vertical" | "horizontal") {
    const tab = this.activeTab;
    if (!tab || tab.panes.length >= MAX_PANES) return;
    const source = tab.panes.find((p) => p.id === tab.activePaneId) ?? tab.panes[0];
    const pane: Pane = { id: nextId("pane"), target: structuredClone($state.snapshot(source.target)) as PaneTarget };
    tab.panes.push(pane);
    tab.layout = split($state.snapshot(tab.layout) as LayoutNode, source.id, pane.id, direction === "vertical" ? "row" : "column");
    tab.activePaneId = pane.id;
  }

  /**
   * Split the active pane and open `target` in the new one (the tmux monitor opens a session this way). "vertical" puts the
   * new pane to the right, "horizontal" below. Returns false when the tab is already full.
   */
  splitWith(direction: "vertical" | "horizontal", target: PaneTarget): boolean {
    const tab = this.activeTab;
    if (!tab || tab.panes.length >= MAX_PANES) return false;
    const source = tab.panes.find((p) => p.id === tab.activePaneId) ?? tab.panes[0];
    const pane: Pane = { id: nextId("pane"), target };
    tab.panes.push(pane);
    tab.layout = split($state.snapshot(tab.layout) as LayoutNode, source.id, pane.id, direction === "vertical" ? "row" : "column");
    tab.activePaneId = pane.id;
    // Terminals live in the Hosts layouts, not in pages.
    if (this.view === "sftp" || PAGE_VIEWS.includes(this.view)) this.view = "hosts";
    return true;
  }

  closePane(tabId: string, paneId: string) {
    const tab = this.tabs.find((t) => t.id === tabId);
    if (!tab) return;
    delete this.paneInfo[paneId];
    this.#afterClose(tab.panes.filter((p) => p.id === paneId));
    if (tab.zoomedPaneId === paneId) tab.zoomedPaneId = undefined;
    const layout = remove($state.snapshot(tab.layout) as LayoutNode, paneId);
    tab.panes = tab.panes.filter((p) => p.id !== paneId);
    if (!layout || tab.panes.length === 0) return this.closeTab(tabId);
    tab.layout = layout;
    if (tab.activePaneId === paneId) tab.activePaneId = paneIds(layout)[0];
  }

  /** Asks the tab area to toggle synchronized input (it owns the prod check). */
  syncRequest = $state(0);

  resizeSplit(tabId: string, splitId: string, ratio: number) {
    const tab = this.tabs.find((t) => t.id === tabId);
    if (tab) tab.layout = setRatio($state.snapshot(tab.layout) as LayoutNode, splitId, ratio);
  }

  /**
   * Moves the active pane to its spatial neighbour in a split (Alt+Arrow).
   * Picks the closest pane whose centre lies in that direction, weighting a
   * sideways offset more than distance so an aligned neighbour wins over a
   * nearer but diagonal one.
   */
  focusPane(direction: "left" | "right" | "up" | "down") {
    const tab = this.activeTab;
    if (!tab || tab.panes.length < 2) return;
    const rects = layoutRects($state.snapshot(tab.layout) as LayoutNode).panes;
    const cur = rects.get(tab.activePaneId);
    if (!cur) return;
    const curCenter = { x: cur.x + cur.w / 2, y: cur.y + cur.h / 2 };
    let best: string | null = null;
    let bestScore = Infinity;
    for (const [id, r] of rects) {
      if (id === tab.activePaneId) continue;
      const center = { x: r.x + r.w / 2, y: r.y + r.h / 2 };
      const dx = center.x - curCenter.x;
      const dy = center.y - curCenter.y;
      let primary: number;
      let perpendicular: number;
      if (direction === "left" || direction === "right") {
        primary = direction === "left" ? -dx : dx;
        perpendicular = dy;
      } else {
        primary = direction === "up" ? -dy : dy;
        perpendicular = dx;
      }
      if (primary <= 0.01) continue;
      const score = primary + Math.abs(perpendicular) * 2;
      if (score < bestScore) {
        bestScore = score;
        best = id;
      }
    }
    if (best) tab.activePaneId = best;
  }

  /** Swaps two panes' targets, keeping their positions in the split. */
  swapPanes(tabId: string, paneId: string, otherId: string) {
    const tab = this.tabs.find((t) => t.id === tabId);
    const a = tab?.panes.find((p) => p.id === paneId);
    const b = tab?.panes.find((p) => p.id === otherId);
    if (!a || !b) return;
    const target = a.target;
    a.target = b.target;
    b.target = target;
  }

  /** Move a tab to `toIndex` (drag to reorder). */
  moveTab(tabId: string, toIndex: number) {
    const from = this.tabs.findIndex((t) => t.id === tabId);
    if (from < 0) return;
    const [tab] = this.tabs.splice(from, 1);
    this.tabs.splice(Math.max(0, Math.min(toIndex, this.tabs.length)), 0, tab);
  }

  /** Forget every open tab and transient UI; used when the vault locks. */
  resetSession() {
    this.tabs = [];
    this.activeTabId = null;
    this.paneInfo = {};
    this.modal = null;
    this.paletteOpen = false;
    this.sftpVisited = false;
  }

  toggleGroup(path: string) {
    const next = new Set(settings.collapsedGroups);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    settings.collapsedGroups = [...next];
  }

  collapseGroups(paths: string[]) {
    settings.collapsedGroups = [...new Set([...settings.collapsedGroups, ...paths])];
  }

  expandAllGroups() {
    settings.collapsedGroups = [];
  }

  toggleSidebar() {
    settings.prefs.shellFocus = false;
    settings.prefs.sidebarHidden = !settings.prefs.sidebarHidden;
  }

  /** Whether a terminal to this host is open now: "connected", "connecting" (or reconnecting), or null for none. */
  hostSessionStatus(hostId: Uuid): "connected" | "connecting" | null {
    let connecting = false;
    for (const t of this.tabs) {
      for (const p of t.panes) {
        if (p.target.kind !== "host" || p.target.hostId !== hostId) continue;
        const k = this.paneInfo[p.id]?.status;
        if (k === "connected") return "connected";
        if (k === "connecting" || k === "new_host_key") connecting = true;
      }
    }
    return connecting ? "connecting" : null;
  }

  /** Hide or show the right dock. Leaves Shell focus, since the person asked to see something. */
  toggleRightPanel() {
    settings.prefs.shellFocus = false;
    settings.prefs.rightPanelOpen = !settings.prefs.rightPanelOpen;
    this.#revealTerminals();
  }

  toggleBottomPanel() {
    settings.prefs.shellFocus = false;
    settings.prefs.bottomPanelOpen = !settings.prefs.bottomPanelOpen;
    this.#revealTerminals();
  }

  /** Shell focus: every panel hidden. Ending it restores what was showing before, not everything. */
  toggleShellFocus() {
    const p = settings.prefs;
    const next = toggleFocus(p.shellFocus, { left: !p.sidebarHidden, right: p.rightPanelOpen, bottom: p.bottomPanelOpen }, p.focusRestore);
    p.focusRestore = next.saved;
    p.shellFocus = next.focused;
    p.sidebarHidden = !next.show.left;
    p.rightPanelOpen = next.show.right;
    p.bottomPanelOpen = next.show.bottom;
    this.#revealTerminals();
  }

  /** Panels belong to the terminals: show those, not a page, so the change is seen. */
  #revealTerminals() {
    if (PAGE_VIEWS.includes(this.view) || this.view === "sftp") this.view = "hosts";
    // The shortcut must not take the keyboard away from the shell.
    if (typeof document !== "undefined") setTimeout(() => document.querySelector<HTMLElement>("[data-active-pane='true'] .xterm-helper-textarea")?.focus(), 0);
  }

  // -- terminals in the bottom panel: their own sessions, kept while the panel is hidden ----------------

  dockTerminals = $state<{ pane: Pane; title: string }[]>([]);
  activeDockTerminal = $state<string | null>(null);

  /** A new shell in the bottom panel, on the host (or local shell) of the focused pane. */
  addDockTerminal() {
    const src = this.activeTab?.panes.find((p) => p.id === this.activeTab?.activePaneId)?.target;
    let target: PaneTarget = { kind: "local" } as PaneTarget;
    let title = "Local";
    if (src && (src.kind === "host" || src.kind === "adhoc" || src.kind === "local")) {
      // Never repeat a one-off command the tab was opened with.
      target = src.kind === "host" ? { kind: "host", hostId: src.hostId } : src.kind === "local" ? { kind: "local", ...(src.shellId ? { shellId: src.shellId } : {}) } : ({ ...src } as PaneTarget);
      title = paneLabel(src).split(" · ")[0];
    }
    const pane: Pane = { id: nextId("dock"), target };
    this.dockTerminals.push({ pane, title });
    this.activeDockTerminal = pane.id;
    settings.prefs.bottomPanelTab = "terminal";
    settings.prefs.bottomPanelOpen = true;
    settings.prefs.shellFocus = false;
  }

  closeDockTerminal(id: string) {
    const i = this.dockTerminals.findIndex((d) => d.pane.id === id);
    if (i < 0) return;
    this.dockTerminals.splice(i, 1);
    delete this.paneInfo[id];
    if (this.activeDockTerminal === id) this.activeDockTerminal = this.dockTerminals[Math.max(0, i - 1)]?.pane.id ?? null;
  }
}

export const ui = new UiStore();
