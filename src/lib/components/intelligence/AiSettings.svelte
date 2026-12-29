<script lang="ts">
  // The two AI switches as the Settings page shows them. They are the same ones as under Insights, Privacy.
  import { onMount } from "svelte";
  import { intelligence, type IntelTab } from "$lib/stores/intelligence.svelte";
  import { ui } from "$lib/stores/ui.svelte";

  const s = $derived(intelligence.settings);
  onMount(() => {
    if (!intelligence.view) void intelligence.load();
  });
  function open(tab: IntelTab) {
    intelligence.tab = tab;
    ui.view = "intelligence";
  }
</script>

<div class="space-y-3">
  <label class="flex items-start gap-3 text-sm">
    <input type="checkbox" class="mt-1" checked={s?.ai_enabled ?? false} disabled={!s} onchange={(e) => { const on = e.currentTarget.checked; void intelligence.save((n) => (n.ai_enabled = on)); }} />
    <span><span class="font-medium">Enable AI</span><span class="block text-xs text-fg-muted">Off by default. While off, no provider is contacted. Switching off cancels anything running.</span></span>
  </label>
  <label class="flex items-start gap-3 text-sm {s?.ai_enabled ? '' : 'opacity-50'}">
    <input type="checkbox" class="mt-1" checked={s?.external_ai_enabled ?? false} disabled={!s?.ai_enabled} onchange={(e) => { const on = e.currentTarget.checked; void intelligence.save((n) => (n.external_ai_enabled = on)); }} />
    <span><span class="font-medium">Enable external AI</span><span class="block text-xs text-fg-muted">Needed for Sub2API, OpenAI, Anthropic and every other provider that is not a model server on this computer.</span></span>
  </label>
  {#if intelligence.error}<p class="text-xs text-danger" role="alert">{intelligence.error}</p>{/if}
  <div class="flex flex-wrap gap-2">
    <button type="button" class="btn-secondary py-1 text-xs" disabled={!s} onclick={() => open("providers")}>Providers and connection test…</button>
    <button type="button" class="btn-ghost py-1 text-xs" disabled={!s} onclick={() => open("privacy")}>What is shared…</button>
  </div>
</div>
