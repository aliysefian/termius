<script lang="ts">
  // Local Services: the services saved here, which of them are running, and the selected one's details. Saved is not
  // running: nothing starts by itself, and a service shows as running only while the backend says it is.
  import { onMount } from "svelte";
  import { Play, Plus, Search, Square } from "lucide-svelte";
  import Badge from "../Badge.svelte";
  import Illustration from "../Illustration.svelte";
  import CreateServiceDialog from "./CreateServiceDialog.svelte";
  import ServiceDetails from "./ServiceDetails.svelte";
  import { STATE_TEXT, TYPE_TEXT, bindText, failureText, stateOf, stateTone } from "$lib/localservices";
  import { localServices } from "$lib/stores/localservices.svelte";

  let creating = $state(false);
  let editing = $state<string | null>(null);
  let now = $state(Date.now());

  const rows = $derived(localServices.shown);
  const selected = $derived(localServices.selected);

  onMount(() => {
    let off: (() => void) | undefined;
    let gone = false;
    void localServices.subscribe().then((f) => (gone ? f() : (off = f)));
    const clock = setInterval(() => (now = Date.now()), 1000);
    return () => {
      gone = true;
      off?.();
      clearInterval(clock);
    };
  });

  // A service deleted elsewhere stops being selected.
  $effect(() => {
    if (localServices.loaded && localServices.selectedId && !localServices.rows.some((r) => r.id === localServices.selectedId)) void localServices.select(null);
  });
</script>

<div class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-base">
  <div class="flex min-h-0 flex-1 flex-col gap-5 overflow-hidden p-6 max-md:p-4">
    <header class="flex flex-wrap items-start justify-between gap-3">
      <div class="min-w-0">
        <h1 class="text-xl font-semibold tracking-tight">Local Services</h1>
        <p class="mt-0.5 text-sm text-fg-muted">Run lightweight networking tools directly from SSHVault.</p>
      </div>
      <button class="btn-primary" onclick={() => (creating = true)}><Plus size={15} /> Create Service</button>
    </header>

    {#if localServices.loaded && localServices.rows.length === 0}
      <div class="anim-rise m-auto max-w-sm text-center">
        <Illustration scene="tunnels" size={140} />
        <h2 class="mt-2 text-[16px] font-semibold leading-6">No local services yet</h2>
        <p class="mt-1 text-sm text-fg-muted">Share a folder for download, or catch webhook requests to see what they contain. Both listen on this computer only and stop when you close SSHVault.</p>
        <button class="btn-primary mt-4" onclick={() => (creating = true)}><Plus size={15} /> Create Service</button>
      </div>
    {:else}
      <div class="flex min-h-0 flex-1 gap-4 max-lg:flex-col">
        <section class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-xl border border-line bg-panel" aria-label="Services">
          <div class="relative border-b border-line p-3">
            <Search size={14} class="pointer-events-none absolute left-5.5 top-1/2 -translate-y-1/2 text-fg-muted" aria-hidden="true" />
            <input class="input h-9 py-0 pl-8 text-sm" placeholder="Search services…" aria-label="Search services" bind:value={localServices.query} />
          </div>
          <div class="min-h-0 flex-1 overflow-auto">
            <table class="w-full text-left text-sm">
              <thead class="sticky top-0 bg-panel text-xs text-fg-muted">
                <tr><th class="px-4 py-2 font-medium">Service</th><th class="px-3 py-2 font-medium">Bind</th><th class="px-3 py-2 font-medium">Status</th><th class="px-4 py-2 text-right font-medium">Actions</th></tr>
              </thead>
              <tbody>
                {#each rows as r (r.id)}
                  {@const st = stateOf(r.runtime)}
                  <tr class="cursor-pointer border-t border-line hover:bg-panel-hover {localServices.selectedId === r.id ? 'bg-accent/10' : ''}" onclick={() => void localServices.select(r.id)}>
                    <td class="px-4 py-2.5">
                      <button class="text-left font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent" aria-current={localServices.selectedId === r.id ? "true" : undefined} onclick={(e) => { e.stopPropagation(); void localServices.select(r.id); }}>{r.def.name}</button>
                      <span class="block text-xs text-fg-muted">{TYPE_TEXT[r.def.type]}</span>
                    </td>
                    <td class="px-3 py-2.5 font-mono text-xs">{bindText(r.def, r.runtime)}</td>
                    <td class="px-3 py-2.5"><Badge tone={stateTone(st)} title={failureText(r.runtime) ?? undefined}>{STATE_TEXT[st]}</Badge></td>
                    <td class="px-4 py-2.5 text-right">
                      {#if st === "running"}
                        <button class="btn-secondary h-8" disabled={!!localServices.pending[r.id]} aria-label="Stop {r.def.name}" onclick={(e) => { e.stopPropagation(); void localServices.stop(r.id); }}><Square size={13} /> Stop</button>
                      {:else}
                        <button class="btn-secondary h-8" disabled={!!localServices.pending[r.id] || st === "starting"} aria-label="Start {r.def.name}" onclick={(e) => { e.stopPropagation(); void localServices.start(r.id); }}><Play size={13} /> Start</button>
                      {/if}
                    </td>
                  </tr>
                {/each}
                {#if rows.length === 0 && localServices.rows.length > 0}
                  <tr><td colspan="4" class="px-4 py-8 text-center text-sm text-fg-muted">No service matches "{localServices.query}".</td></tr>
                {/if}
              </tbody>
            </table>
          </div>
          <div class="border-t border-line px-4 py-2 text-xs text-fg-muted">{localServices.rows.length} service{localServices.rows.length === 1 ? "" : "s"} · {localServices.runningCount} running</div>
        </section>

        <aside class="flex min-h-0 shrink-0 overflow-hidden rounded-xl border border-line bg-panel lg:w-[26rem] max-lg:h-80" aria-label="Service details">
          {#if selected}
            {#key selected.id}<ServiceDetails row={selected} {now} onedit={() => (editing = selected.id)} />{/key}
          {:else}
            <div class="m-auto max-w-[16rem] p-6 text-center text-sm text-fg-muted">Select a service to see its state, activity and settings.</div>
          {/if}
        </aside>
      </div>
    {/if}
  </div>
</div>

{#if creating}{#key "new"}<CreateServiceDialog onclose={() => (creating = false)} />{/key}{/if}
{#if editing}{#key editing}<CreateServiceDialog editId={editing} onclose={() => (editing = null)} />{/key}{/if}
