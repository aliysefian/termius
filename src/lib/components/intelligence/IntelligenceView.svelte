<script lang="ts">
  // Infrastructure Intelligence. Overview works without AI; the assistant appears only once AI is switched on, and a
  // build without AI has no AI or MCP tab at all.
  import { onMount } from "svelte";
  import { intelligence, type IntelTab } from "$lib/stores/intelligence.svelte";
  import OverviewTab from "./OverviewTab.svelte";
  import TimelineTab from "./TimelineTab.svelte";
  import AssistantTab from "./AssistantTab.svelte";
  import ProvidersTab from "./ProvidersTab.svelte";
  import PrivacyTab from "./PrivacyTab.svelte";
  import McpTab from "./McpTab.svelte";
  import ActivityTab from "./ActivityTab.svelte";

  const ai = $derived(intelligence.view?.ai_available ?? false);
  const tabs = $derived<{ id: IntelTab; label: string }[]>([
    { id: "overview", label: "Overview" },
    { id: "timeline", label: "Timeline" },
    ...(ai && intelligence.settings?.ai_enabled ? [{ id: "assistant" as const, label: "AI Assistant" }] : []),
    ...(ai ? [{ id: "providers" as const, label: "Providers" }] : []),
    { id: "privacy", label: "Privacy" },
    ...(ai ? [{ id: "mcp" as const, label: "MCP" }, { id: "activity" as const, label: "Activity" }] : []),
  ]);
  const tab = $derived(tabs.some((t) => t.id === intelligence.tab) ? intelligence.tab : "overview");

  onMount(() => void intelligence.load());

  function onKey(e: KeyboardEvent, i: number) {
    const next = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : null;
    if (next === null) return;
    e.preventDefault();
    intelligence.tab = tabs[(next + tabs.length) % tabs.length].id;
    queueMicrotask(() => document.getElementById(`intel-tab-${intelligence.tab}`)?.focus());
  }
</script>

<div class="flex min-h-0 min-w-0 flex-1 flex-col bg-base">
  <div class="flex flex-wrap items-center gap-1 border-b border-line px-6 pt-3 max-md:px-4" role="tablist" aria-label="Intelligence">
    {#each tabs as t, i (t.id)}
      <button
        id="intel-tab-{t.id}"
        role="tab"
        aria-selected={tab === t.id}
        aria-controls="intel-panel"
        tabindex={tab === t.id ? 0 : -1}
        class="-mb-px border-b-2 px-3 py-2 text-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent {tab === t.id ? 'border-accent font-medium text-fg' : 'border-transparent text-fg-muted hover:text-fg'}"
        onclick={() => (intelligence.tab = t.id)}
        onkeydown={(e) => onKey(e, i)}>{t.label}</button>
    {/each}
    <span class="ml-auto pb-2 text-xs text-fg-muted" role="status">
      {#if !ai}Checks stay on this computer
      {:else if !intelligence.settings?.ai_enabled}AI off: nothing is sent anywhere
      {:else if intelligence.settings.external_ai_enabled}External AI allowed
      {:else}Local AI only{/if}
    </span>
  </div>
  <div id="intel-panel" role="tabpanel" aria-labelledby="intel-tab-{tab}" class="min-h-0 flex-1 overflow-auto">
    <div class="mx-auto flex w-full max-w-4xl flex-col gap-5 p-6 max-md:p-4">
      {#if intelligence.error}<p class="rounded-lg border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger" role="alert">{intelligence.error}</p>{/if}
      {#if !intelligence.view}<p class="text-sm text-fg-muted">Loading…</p>
      {:else if tab === "assistant"}<AssistantTab />
      {:else if tab === "timeline"}<TimelineTab />
      {:else if tab === "providers"}<ProvidersTab />
      {:else if tab === "privacy"}<PrivacyTab />
      {:else if tab === "mcp"}<McpTab />
      {:else if tab === "activity"}<ActivityTab />
      {:else}<OverviewTab />{/if}
    </div>
  </div>
</div>
