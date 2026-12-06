<script lang="ts">
  // The Tools workspace: Tunnels, Network Diagnostics and Local Services under one entry in the side rail, so they
  // sit together without another rail item. Which one is open lives in the UI store and is kept while you are away.
  import DiagnosticsView from "./DiagnosticsView.svelte";
  import LocalServicesView from "./LocalServicesView.svelte";
  import TunnelsView from "../tunnels/TunnelsView.svelte";
  import { ui, type ToolsTab } from "$lib/stores/ui.svelte";

  const TABS: { id: ToolsTab; label: string }[] = [
    { id: "tunnels", label: "Tunnels" },
    { id: "diagnostics", label: "Network Diagnostics" },
    { id: "services", label: "Local Services" },
  ];

  function onKey(e: KeyboardEvent, i: number) {
    const next = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? TABS.length - 1 : null;
    if (next === null) return;
    e.preventDefault();
    ui.toolsTab = TABS[(next + TABS.length) % TABS.length].id;
    queueMicrotask(() => document.getElementById(`tools-tab-${ui.toolsTab}`)?.focus());
  }
</script>

<div class="flex min-h-0 min-w-0 flex-1 flex-col bg-base">
  <div class="flex gap-1 border-b border-line px-6 pt-3 max-md:px-4" role="tablist" aria-label="Tools">
    {#each TABS as t, i (t.id)}
      <button
        id="tools-tab-{t.id}"
        role="tab"
        aria-selected={ui.toolsTab === t.id}
        aria-controls="tools-panel"
        tabindex={ui.toolsTab === t.id ? 0 : -1}
        class="-mb-px border-b-2 px-3 py-2 text-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent {ui.toolsTab === t.id ? 'border-accent font-medium text-fg' : 'border-transparent text-fg-muted hover:text-fg'}"
        onclick={() => (ui.toolsTab = t.id)}
        onkeydown={(e) => onKey(e, i)}>{t.label}</button>
    {/each}
  </div>
  <div id="tools-panel" role="tabpanel" aria-labelledby="tools-tab-{ui.toolsTab}" class="flex min-h-0 min-w-0 flex-1">
    {#if ui.toolsTab === "diagnostics"}<DiagnosticsView />
    {:else if ui.toolsTab === "services"}<LocalServicesView />
    {:else}<TunnelsView />{/if}
  </div>
</div>
