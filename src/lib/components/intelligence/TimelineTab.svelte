<script lang="ts">
  // What changed between saved checks, and two checks of one host side by side. All local.
  import { onMount } from "svelte";
  import { compareRows, describeChange, type Comparison, type Timeline } from "$lib/intelligence";
  import { intelligence } from "$lib/stores/intelligence.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";
  import * as api from "$lib/api";
  import { errorMessage } from "$lib/types";

  let hours = $state(24);
  let host = $state("");
  let data = $state<Timeline>({ events: [], snapshots: 0 });
  let comparison = $state<Comparison | null>(null);
  let error = $state("");
  const name = (id: string) => vaultStore.hostById.get(id)?.data?.label ?? "Removed host";
  const hosts = $derived(vaultStore.hosts.filter((h) => !h.data?.protocol || h.data.protocol === "ssh"));
  const events = $derived(data.events.filter((e) => !host || e.host_id === host));

  async function load() {
    error = "";
    try {
      data = await api.intelligence.timeline(hours);
      comparison = host ? await api.intelligence.compare(host, hours) : null;
    } catch (e) {
      error = errorMessage(e);
    }
  }
  onMount(() => void load());
</script>

<div class="flex flex-wrap items-end gap-3">
  <div>
    <label class="label" for="t-range">Range</label>
    <select id="t-range" class="input h-9 text-sm" bind:value={hours} onchange={() => void load()}>
      <option value={1}>Last hour</option><option value={24}>Last day</option><option value={168}>Last week</option><option value={720}>Last 30 days</option>
    </select>
  </div>
  <div>
    <label class="label" for="t-host">Host</label>
    <select id="t-host" class="input h-9 text-sm" bind:value={host} onchange={() => void load()}>
      <option value="">All hosts</option>
      {#each hosts as h (h.id)}<option value={h.id}>{h.data?.label}</option>{/each}
    </select>
  </div>
  <button type="button" class="btn-ghost" onclick={() => void load()}>Refresh</button>
  <button type="button" class="btn-ghost ml-auto text-danger" onclick={() => void api.intelligence.clearHistory().then(load)}>Delete history</button>
</div>
{#if error}<p class="text-sm text-danger" role="alert">{error}</p>{/if}
{#if intelligence.settings && !intelligence.settings.history_enabled}<p class="text-sm text-warning">History is switched off under Privacy.</p>{/if}

{#if comparison?.now}
  <table class="w-full rounded-xl border border-line bg-panel text-sm">
    <caption class="pb-1 text-left text-xs text-fg-muted">
      {comparison.then ? `${new Date(comparison.then.at_ms).toLocaleString()} compared with ${new Date(comparison.now.at_ms).toLocaleString()}` : "No check that old yet, so there is nothing to compare with."}
    </caption>
    <thead><tr class="text-left text-xs text-fg-muted"><th class="p-2">Figure</th><th class="p-2">Then</th><th class="p-2">Latest</th></tr></thead>
    <tbody>{#each compareRows(comparison) as r (r.label)}<tr class="border-t border-line"><th scope="row" class="p-2 text-left font-normal">{r.label}</th><td class="p-2 tabular-nums">{r.then}</td><td class="p-2 tabular-nums">{r.now}</td></tr>{/each}</tbody>
  </table>
{/if}

<p class="text-xs text-fg-muted">{data.snapshots} saved checks in this range. Times are when a change was noticed; one change following another does not show it caused it.</p>
<ul class="space-y-1 text-sm">
  {#each events as e, i (i)}
    <li class="flex flex-wrap gap-x-3 border-b border-line py-1">
      <span class="tabular-nums text-fg-muted">{new Date(e.at_ms).toLocaleString()}</span>
      <span class="font-medium">{name(e.host_id)}</span>
      <span>{describeChange(e.change)}</span>
    </li>
  {:else}
    <li class="text-fg-muted">No changes. A change shows once a host has been checked at least twice.</li>
  {/each}
</ul>
