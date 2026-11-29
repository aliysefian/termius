<script lang="ts">
  import { ChevronDown, ChevronRight, Play, Server, Settings2 } from "lucide-svelte";
  import AccountPicker from "./AccountPicker.svelte";
  import { connectTarget, serverGroups } from "$lib/servers";
  import { ui } from "$lib/stores/ui.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";
  import type { GroupNode } from "$lib/tree";

  // A server's row in the host list: its name and how many accounts it has, with the accounts as the rows beneath.
  // It is the same kind of row as a folder (it folds, and arrow keys move through it), but it is a machine, not a place
  // to file hosts: nothing is dropped on it, and Connect asks which account unless one is marked the default.
  let { node, depth, collapsed, focused }: { node: GroupNode; depth: number; collapsed: boolean; focused: boolean } = $props();
  const indent = $derived(`${depth * 12 + 8}px`);
  const treeKey = $derived(`g:${node.path}`);
  let picking = $state(false);
  const group = $derived(node.server ? serverGroups(node.hosts).get(node.server.id) : undefined);
  const count = $derived(node.hosts.length);
  const label = $derived(`${count} account${count === 1 ? "" : "s"}`);
  const connected = $derived(node.hosts.some((h) => ui.hostSessionStatus(h.id) === "connected"));

  function connect() {
    const target = node.server ? connectTarget({ id: node.server.id, name: node.name, members: node.hosts, defaultId: node.server.defaultId }) : null;
    const host = target ? vaultStore.hostById.get(target) : undefined;
    // One marked default connects at once; with none, or a default that is gone, the person chooses.
    if (host?.data) ui.openTerminal(host.id, host.data.label);
    else picking = true;
  }
</script>

<div
  class="group relative flex items-center gap-1.5 rounded-md py-1 pr-1 text-sm text-fg-muted hover:bg-panel-hover"
  style:padding-left={indent}
  role="treeitem"
  aria-expanded={!collapsed}
  aria-selected={false}
  aria-level={depth + 1}
  aria-label="{node.name}, {label}"
  data-tree-key={treeKey}
  tabindex={focused ? 0 : -1}
  ondblclick={connect}
>
  <button class="flex min-w-0 flex-1 items-center gap-1.5 text-left" tabindex="-1" aria-label="{collapsed ? 'Expand' : 'Collapse'} {node.name}" onclick={() => ui.toggleGroup(node.path)}>
    {#if collapsed}<ChevronRight size={14} class="shrink-0" />{:else}<ChevronDown size={14} class="shrink-0" />{/if}
    <span class="h-2 w-2 shrink-0 rounded-full {connected ? 'bg-success' : 'bg-fg-muted/30'}" title={connected ? "Connected" : "Not connected"} aria-hidden="true"></span>
    <Server size={15} class="shrink-0 text-accent" aria-hidden="true" />
    <span class="truncate font-medium text-fg">{node.name}</span>
    <span class="shrink-0 text-xs">{label}</span>
  </button>
  <div class="absolute inset-y-0 right-1 my-auto hidden h-7 items-center rounded-md bg-panel-hover pl-1 group-hover:flex group-focus-within:flex" ondblclick={(e) => e.stopPropagation()} role="presentation">
    <button class="icon-btn h-6 w-6 hover:text-success" title={node.server?.defaultId ? "Connect with the default account" : "Choose an account to connect with"} aria-label="Connect to {node.name}" onclick={(e) => { e.stopPropagation(); if (e.detail < 2) connect(); }}><Play size={12} /></button>
    <button class="icon-btn h-6 w-6" title="Manage this server's connections" aria-label="Manage connections of {node.name}" onclick={(e) => { e.stopPropagation(); if (node.server) ui.modal = { kind: "server-group", serverId: node.server.id }; }}><Settings2 size={12} /></button>
  </div>
  {#if picking && node.server && group}
    <AccountPicker serverId={node.server.id} name={node.name} members={node.hosts} defaultId={node.server.defaultId} onclose={() => (picking = false)} />
  {/if}
</div>
