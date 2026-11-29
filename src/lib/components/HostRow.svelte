<script lang="ts">
  import { Activity, Bot, Copy, CopyPlus, FolderSync, HelpCircle, History, Info, KeyRound, Link2Off, LockKeyhole, Monitor, Pencil, Play, Star, TerminalSquare, Trash2, UserCheck } from "lucide-svelte";
  import Badge from "./Badge.svelte";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { settings } from "$lib/stores/settings.svelte";
  import { sshCommand, timeAgo } from "$lib/sshcmd";
  import { envInfo, errorMessage } from "$lib/types";
  import { ask } from "$lib/dialogs.svelte";
  import { hostDragStart } from "$lib/hostdrag.svelte";
  import { ui } from "$lib/stores/ui.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";
  import { AUTH_LABEL, accountName, authKind, type AuthKind } from "$lib/accounts";
  import { defaultPatches, serverGroups, ungroupPatch } from "$lib/servers";
  import { applyPatches } from "$lib/serverops";
  import type { Host, VaultRecord } from "$lib/types";

  // `account`: the row is one of a server's accounts, so it is named by its login and shows how it authenticates.
  let { host, depth, treeKey, focused, account = false }: { host: VaultRecord<Host>; depth: number; treeKey: string; focused: boolean; account?: boolean } = $props();
  const AUTH_ICON: Record<AuthKind, typeof KeyRound> = { password: LockKeyhole, key: KeyRound, agent: Bot, ask: HelpCircle };
  const d = $derived(host.data!);
  const identityId = $derived(vaultStore.effectiveIdentity(d));
  const identity = $derived(identityId ? vaultStore.identityById.get(identityId)?.data : undefined);
  const kind = $derived(authKind(identity));
  const AuthIcon = $derived(AUTH_ICON[kind]);
  const isDefault = $derived(!!d.server?.default);
  const serverOf = $derived(d.server ? serverGroups(vaultStore.hosts).get(d.server.id) : undefined);
  const jump = $derived(d.jump_host_id ? vaultStore.hostById.get(d.jump_host_id)?.data : undefined);
  const env = $derived(envInfo(d.environment));
  const health = $derived(vaultStore.health[host.id]);
  const indent = $derived(`${depth * 12 + 8}px`);
  const usage = $derived(settings.usage[host.id]);
  const usageText = $derived(usage ? `Last connected ${timeAgo(usage.last)} · ${usage.count} time${usage.count === 1 ? "" : "s"}` : "Never connected from this computer");

  async function copyCommand(e: MouseEvent) {
    e.stopPropagation();
    const cmd = sshCommand({
      host: d,
      hostId: host.id,
      hostById: vaultStore.hostById,
      identityById: vaultStore.identityById,
      identityFor: (h) => vaultStore.effectiveIdentity(h),
      jumpFor: (h, id) => vaultStore.effectiveJump(h, id),
      proxyFor: (h) => vaultStore.proxyById.get(vaultStore.effectiveProxy(h) ?? "")?.data?.spec,
    });
    try {
      await writeText(cmd);
      ui.notify("info", `Copied: ${cmd}`);
    } catch (err) {
      ui.notify("error", errorMessage(err));
    }
  }

  async function copyAddress(e: MouseEvent) {
    e.stopPropagation();
    try {
      await writeText(d.hostname);
      ui.notify("info", `Copied: ${d.hostname}`);
    } catch (err) {
      ui.notify("error", errorMessage(err));
    }
  }

  function connect() {
    ui.openTerminal(host.id, d.label);
  }

  const selected = $derived(ui.selectedHosts.has(host.id));
  /** An open terminal to this host wins over the reachability probe: green means "you are on it". */
  const session = $derived(ui.hostSessionStatus(host.id));
  const dot = $derived(
    session === "connected" ? "bg-success" : session === "connecting" ? "bg-warning animate-pulse" : health?.state === "up" ? "bg-success/60" : health?.state === "down" ? "bg-danger" : "bg-fg-muted/30",
  );
  const dotTitle = $derived(
    session === "connected" ? "Connected" : session === "connecting" ? "Connecting…" : health?.state === "up" ? `Reachable (${health.latency_ms} ms)` : health?.state === "down" ? `Unreachable: ${health.reason}` : "Not connected",
  );
  /** The host the focused terminal is on: the row is outlined, like a selected tab. */
  const current = $derived.by(() => {
    const t = ui.activeTab;
    const target = t?.panes.find((p) => p.id === t.activePaneId)?.target;
    return target?.kind === "host" && target.hostId === host.id;
  });
  const address = $derived(`${d.hostname}${d.port !== 22 ? `:${d.port}` : ""}`);

  /** Ctrl/Shift+click ticks hosts for bulk edit; a plain click clears. */
  function click(e: MouseEvent) {
    if (e.ctrlKey || e.metaKey || e.shiftKey) {
      e.preventDefault();
      ui.toggleHostSelected(host.id);
    } else if (ui.selectedHosts.size) {
      ui.selectedHosts = new Set();
    }
  }

  async function duplicate(e: MouseEvent) {
    e.stopPropagation();
    if (!(await ask(`Duplicate "${d.label}"? A copy is added to the list and opened for editing.`, { title: "Duplicate host", confirm: "Duplicate" }))) return;
    try {
      const rec = await vaultStore.saveHost(null, { ...$state.snapshot(d), label: `${d.label} (copy)`, favorite: false });
      ui.modal = { kind: "host", id: rec.id };
    } catch (err) {
      ui.notify("error", errorMessage(err));
    }
  }

  function remove(e: MouseEvent) {
    e.stopPropagation();
    void vaultStore.requestDeleteHost(host.id);
  }
</script>

<!-- Enter/Space/F2/Delete/arrows are handled by the tree container's keydown
     (HostTree.svelte), which sees this row's keydowns bubble up to it. -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<div
  class="host-row group relative flex cursor-pointer items-center gap-2 rounded-lg py-1.5 pr-1.5 {selected ? 'bg-accent/15 ring-1 ring-inset ring-accent/40' : current ? 'bg-accent/10 ring-1 ring-inset ring-accent/60' : 'hover:bg-panel-hover'}"
  aria-selected={selected}
  aria-current={current ? "true" : undefined}
  aria-level={depth + 1}
  data-tree-key={treeKey}
  onclick={click}
  style:padding-left={indent}
  role="treeitem"
  tabindex={focused ? 0 : -1}
  draggable="true"
  ondragstart={(e) => hostDragStart(e, host.id)}
  ondblclick={connect}
  title="{d.label} · {address}{identity ? ` · ${identity.username}` : ''}{jump ? ` · via ${jump.label}` : ''}. Double-click to connect, Space for details, Ctrl+click to select. {usageText}"
>
  <!-- The host's colour tag is an edge bar; the dot is an open session, else what the last reachability probe saw. -->
  {#if d.color}<span class="absolute inset-y-1 left-0 w-0.5 rounded-full" style:background={d.color} aria-hidden="true"></span>{/if}
  <span class="ml-3 h-2.5 w-2.5 shrink-0 rounded-full {dot}" title={dotTitle} aria-hidden="true"></span>
  {#if account}
    <span class="shrink-0 text-fg-muted" title={AUTH_LABEL[kind]}><AuthIcon size={15} aria-hidden="true" /><span class="sr-only">{AUTH_LABEL[kind]}</span></span>
  {:else}
    <Monitor size={16} class="shrink-0 text-fg-muted" aria-hidden="true" />
  {/if}
  <span class="min-w-0 flex-1 truncate text-[13px] leading-5 {session === 'connected' || current ? 'font-medium text-fg' : ''}">{account ? accountName(d, identity) : d.label}</span>
  {#if account && isDefault}<span class="shrink-0"><Badge tone="accent">Default</Badge></span>{/if}
  <!-- The address is secondary: it shows for the host you are on, and in the tooltip for the rest. -->
  {#if current}<span class="hidden min-w-0 shrink truncate font-mono text-[11px] text-fg-muted @min-[18rem]:inline">{address}</span>{/if}
  {#if env.value}
    <span class="shrink-0 group-hover:invisible group-focus-within:invisible"><Badge tone={env.tone}>{env.short ?? ""}</Badge></span>
  {/if}
  {#if d.favorite}
    <!-- Always visible, so favorites stand out even at narrow widths. -->
    <Star size={12} class="shrink-0 text-warning group-hover:invisible group-focus-within:invisible" fill="currentColor" aria-label="Favorite" />
  {/if}
  <!-- Actions float over the row on hover instead of reserving width, so the
       label keeps the full row when the panel is narrow. -->
  <!-- A double-click that lands on a button here is the button's, not the row's "connect", and Connect itself
       ignores the second click of a double-click: otherwise one double-click opened a tab per click. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    ondblclick={(e) => e.stopPropagation()}
    class="host-actions absolute inset-y-0 right-1 my-auto hidden h-7 items-center rounded-md pl-1
      {selected ? 'bg-panel' : 'bg-panel-hover'} group-hover:flex group-focus-within:flex"
  >
    <button class="icon-btn h-6 w-6 hover:text-success" title="Connect (Enter)" aria-label="Connect" onclick={(e) => { e.stopPropagation(); if (e.detail < 2) connect(); }}>
      <Play size={12} />
    </button>
    <button class="icon-btn h-6 w-6 @max-[16rem]:hidden" title="Open SFTP (Ctrl+E)" aria-label="Open SFTP" onclick={(e) => { e.stopPropagation(); ui.openSftpAt(host.id, ""); }}>
      <FolderSync size={12} />
    </button>
    <button class="icon-btn h-6 w-6 @max-[16rem]:hidden" title="Copy address" aria-label="Copy address" onclick={copyAddress}>
      <CopyPlus size={12} />
    </button>
    {#if !d.protocol || d.protocol === "ssh"}
      <button class="icon-btn h-6 w-6 @max-[16rem]:hidden" title="Diagnose connection" aria-label="Diagnose connection" onclick={(e) => { e.stopPropagation(); ui.diagnoseHost = host.id; }}>
        <Activity size={12} />
      </button>
    {/if}
    <button
      class="icon-btn h-6 w-6 {d.favorite ? 'text-warning' : ''}"
      title={d.favorite ? "Remove from favorites" : "Add to favorites"}
      aria-pressed={!!d.favorite}
      onclick={(e) => {
        e.stopPropagation();
        vaultStore.toggleFavorite(host.id).catch((err) => ui.notify("error", errorMessage(err)));
      }}
    >
      <Star size={12} fill={d.favorite ? "currentColor" : "none"} />
    </button>
    <button class="icon-btn h-6 w-6 @max-[22rem]:hidden" title="Details" onclick={(e) => { e.stopPropagation(); ui.modal = { kind: "host-details", id: host.id }; }}>
      <Info size={12} />
    </button>
    {#if (d.protocol ?? "ssh") === "ssh"}
      <button class="icon-btn h-6 w-6 @max-[22rem]:hidden" title="Config Time-Machine" aria-label="Config Time-Machine" onclick={(e) => { e.stopPropagation(); ui.configHistory = { hostId: host.id }; }}>
        <History size={12} />
      </button>
    {/if}
    <button class="icon-btn h-6 w-6 @max-[22rem]:hidden" title="Copy as ssh command" onclick={copyCommand}>
      <TerminalSquare size={12} />
    </button>
    <button class="icon-btn h-6 w-6 @max-[22rem]:hidden" title="Duplicate" onclick={duplicate}>
      <Copy size={12} />
    </button>
    {#if account && serverOf}
      {#if !isDefault}
        <button class="icon-btn h-6 w-6 @max-[22rem]:hidden" title="Make this the account Connect uses" aria-label="Make default account" onclick={(e) => { e.stopPropagation(); void applyPatches(defaultPatches(serverOf, host.id)); }}><UserCheck size={12} /></button>
      {/if}
      <button class="icon-btn h-6 w-6 @max-[22rem]:hidden" title="Remove from the server (the connection is kept)" aria-label="Remove from server" onclick={(e) => { e.stopPropagation(); void applyPatches(ungroupPatch(host)); }}><Link2Off size={12} /></button>
    {/if}
    <button class="icon-btn h-6 w-6" title="Edit" onclick={(e) => { e.stopPropagation(); ui.modal = { kind: "host", id: host.id }; }}>
      <Pencil size={12} />
    </button>
    <button class="icon-btn h-6 w-6 hover:text-danger" title="Delete" onclick={remove}>
      <Trash2 size={12} />
    </button>
  </div>
</div>
