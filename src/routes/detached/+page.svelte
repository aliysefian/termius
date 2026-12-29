<script lang="ts">
  import { Maximize2, Minimize2, Pin, PinOff, SquareArrowOutDownLeft, X } from "lucide-svelte";
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import TerminalPane from "$lib/components/TerminalPane.svelte";
  import MasterPasswordPrompt from "$lib/components/MasterPasswordPrompt.svelte";
  import Spinner from "$lib/components/Spinner.svelte";
  import { MAIN_WINDOW, terminals, type WindowInfo } from "$lib/detach";
  import { STATUS_DOT, ui } from "$lib/stores/ui.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";
  import { errorMessage } from "$lib/types";
  import type { UnlistenFn } from "@tauri-apps/api/event";

  // A detached terminal window: the terminal, who it is connected as, and where else it can go. No sidebar, and no part
  // of the main window's reach. The session is not this window's: closing it sends the terminal back to the main window.
  const win = getCurrentWindow();
  let ready = $state(false);
  let problem = $state<string | null>(null);
  let fullscreen = $state(false);
  let onTop = $state(false);
  let menu = $state(false);
  let others = $state<WindowInfo[]>([]);

  const tab = $derived(ui.tabs.find((t) => t.id === ui.activeTabId) ?? ui.tabs[0]);
  const pane = $derived(tab?.panes[0]);
  const host = $derived(pane?.target.kind === "host" ? vaultStore.hostById.get(pane.target.hostId)?.data : undefined);
  const user = $derived.by(() => {
    const id = vaultStore.effectiveIdentity(host);
    return (id && vaultStore.identityById.get(id)?.data?.username) || "";
  });
  const status = $derived(pane ? (ui.paneInfo[pane.id]?.status ?? "connecting") : "connecting");
  const STATUS_TEXT: Record<string, string> = { connected: "Connected", connecting: "Connecting", error: "Error", disconnected: "Disconnected", new_host_key: "Checking host key", host_key_changed: "Host key changed" };
  const title = $derived(tab ? (tab.customTitle ?? tab.title) : "");

  $effect(() => {
    if (title) void win.setTitle(`SSHVault — ${title}`).catch(() => {});
  });
  // The last terminal left (moved on, or its session ended): nothing to show, so the window goes.
  $effect(() => {
    if (ready && ui.tabs.length === 0 && !problem) void win.destroy();
  });
  // The vault was locked: the sessions are ended, and a window of terminals has nothing left to show.
  $effect(() => {
    if (ready && !vaultStore.unlocked) void win.destroy();
  });

  async function moveTo(to: string) {
    menu = false;
    if (!tab || !pane) return;
    try {
      // This window keeps the terminal, working, until the other window has it; then the window is told it has gone.
      await terminals.move(pane.id, to, title, $state.snapshot(pane) as typeof pane);
    } catch (e) {
      ui.notify("error", errorMessage(e));
    }
  }
  async function openMenu() {
    menu = !menu;
    if (menu) others = await terminals.windows().catch(() => []);
  }
  async function toggleFullscreen() {
    fullscreen = !fullscreen;
    await win.setFullscreen(fullscreen).catch(() => (fullscreen = !fullscreen));
  }
  async function toggleTop() {
    onTop = !onTop;
    await win.setAlwaysOnTop(onTop).catch(() => (onTop = !onTop));
  }

  onMount(() => {
    const off: Promise<UnlistenFn>[] = [];
    (async () => {
      await vaultStore.init();
      if (!vaultStore.unlocked) {
        problem = "The vault is locked, so there is nothing to show here.";
        return;
      }
      // What was announced before this page could listen: asked for, so it cannot be missed.
      const waiting = await terminals.incoming();
      for (const i of waiting) if (i.info) ui.adoptPane(i.info.pane, i.info.title);
      if (ui.tabs.length === 0) {
        problem = "No terminal was handed to this window. It may have been moved back already.";
        return;
      }
      off.push(terminals.onIncoming((i) => i.info && ui.adoptPane(i.info.pane, i.info.title)));
      // The terminal belongs to another window now: let go of it, without ending the session.
      off.push(terminals.onMoved((e) => ui.releasePane(e.pane_id)));
      off.push(terminals.onMoveFailed((e) => ui.notify("error", `The terminal could not be moved: ${e.reason}`)));
      ready = true;
    })().catch((e) => (problem = errorMessage(e)));
    return () => off.forEach((p) => void p.then((f) => f()));
  });
</script>

<div class="flex h-screen max-h-screen min-h-0 w-screen flex-col overflow-hidden bg-base text-fg" data-testid="detached-window">
  {#if problem}
    <div class="m-auto max-w-sm space-y-3 p-6 text-center text-sm">
      <p>{problem}</p>
      <button class="btn-secondary" onclick={() => win.destroy()}>Close this window</button>
    </div>
  {:else if !ready}
    <div class="flex flex-1 items-center justify-center"><Spinner label="Opening the terminal…" /></div>
  {:else}
    <header class="flex h-9 shrink-0 items-center gap-2 border-b border-line bg-panel px-3 text-xs">
      <span class="h-2 w-2 shrink-0 rounded-full {STATUS_DOT[status]}" aria-hidden="true"></span>
      <span class="shrink-0 text-fg-muted">{STATUS_TEXT[status] ?? status}</span>
      <span class="min-w-0 flex-1 truncate font-medium" title={host ? `${host.hostname}:${host.port}` : title}>{user ? `${user}@` : ""}{host?.label ?? title}</span>
      {#if ui.tabs.length > 1}
        <div class="flex gap-1" role="tablist" aria-label="Terminals in this window">
          {#each ui.tabs as t (t.id)}
            <button role="tab" aria-selected={t.id === ui.activeTabId} class="max-w-32 truncate rounded px-2 py-0.5 {t.id === ui.activeTabId ? 'bg-accent text-white' : 'text-fg-muted hover:bg-panel-hover'}" onclick={() => (ui.activeTabId = t.id)}>{t.customTitle ?? t.title}</button>
          {/each}
        </div>
      {/if}
      <div class="relative">
        <button class="btn-secondary h-6 py-0 text-xs" aria-haspopup="menu" aria-expanded={menu} onclick={openMenu}><SquareArrowOutDownLeft size={13} /> Move</button>
        {#if menu}
          <button class="fixed inset-0 z-30 cursor-default" aria-label="Close menu" tabindex="-1" onclick={() => (menu = false)}></button>
          <div class="absolute right-0 top-full z-40 mt-1 w-56 rounded-md border border-line bg-panel py-1 shadow-2xl" role="menu">
            <button class="w-full px-3 py-1.5 text-left hover:bg-panel-hover" role="menuitem" onclick={() => moveTo(MAIN_WINDOW)}>Move to the main window</button>
            {#each others as w (w.label)}{#if w.label !== MAIN_WINDOW}<button class="w-full truncate px-3 py-1.5 text-left hover:bg-panel-hover" role="menuitem" onclick={() => moveTo(w.label)}>Move to {w.title.replace(/^SSHVault — /, "") || w.label}</button>{/if}{/each}
          </div>
        {/if}
      </div>
      <button class="icon-btn h-6 w-6 {onTop ? 'text-accent' : ''}" title={onTop ? "Stop keeping on top" : "Keep on top"} aria-label="Keep on top" aria-pressed={onTop} onclick={toggleTop}>{#if onTop}<PinOff size={13} />{:else}<Pin size={13} />{/if}</button>
      <button class="icon-btn h-6 w-6" title={fullscreen ? "Leave full screen" : "Full screen"} aria-label="Full screen" aria-pressed={fullscreen} onclick={toggleFullscreen}>{#if fullscreen}<Minimize2 size={13} />{:else}<Maximize2 size={13} />{/if}</button>
    </header>
    <div class="relative min-h-0 flex-1 overflow-hidden">
      {#each ui.tabs as t (t.id)}
        <div class="absolute inset-0 {t.id === ui.activeTabId ? 'flex flex-col' : 'hidden'}">
          <TerminalPane pane={t.panes[0]} active={t.id === ui.activeTabId} broadcast={null} />
        </div>
      {/each}
    </div>
  {/if}
</div>

<!-- Filling a sudo password can ask for it here too. -->
<MasterPasswordPrompt />

{#if ui.toasts.length}
  <div class="fixed bottom-3 right-3 z-50 flex max-w-sm flex-col gap-2" role="status" aria-live="polite">
    {#each ui.toasts as toast (toast.id)}
      <div class="flex items-start gap-2 rounded-md border border-line bg-panel px-3 py-2 text-xs shadow-2xl {toast.kind === 'error' ? 'text-danger' : ''}">
        <span class="min-w-0 flex-1 break-words">{toast.text}</span>
        <button class="shrink-0 text-fg-muted hover:text-fg" aria-label="Dismiss" onclick={() => ui.dismissToast(toast.id)}><X size={12} /></button>
      </div>
    {/each}
  </div>
{/if}
