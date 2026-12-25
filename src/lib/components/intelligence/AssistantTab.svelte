<script lang="ts">
  // Ask, look at exactly what would be sent, then send. Answers are shown as plain text: no Markdown, no links, no
  // images, nothing that loads or runs.
  import { PRESETS, resolveRefs, type Preset } from "$lib/intelligence";
  import { intelligence } from "$lib/stores/intelligence.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";

  const providers = $derived((intelligence.settings?.providers ?? []).filter((p) => p.enabled));
  let chosen = $state("");
  const providerId = $derived(providers.find((p) => p.id === chosen)?.id ?? providers.find((p) => p.id === intelligence.settings?.default_provider)?.id ?? providers[0]?.id ?? "");
  let preset = $state<Preset>("summary");
  let text = $state("");
  const freeText = $derived(intelligence.settings?.allow_free_text === true);
  const label = (id: string) => vaultStore.hostById.get(id)?.data?.label;

  function review() {
    const typed = freeText ? text.trim() : "";
    void intelligence.prepare(providerId, typed ? { kind: "text", value: typed } : { kind: "preset", value: preset }, typed || PRESETS.find((p) => p.value === preset)!.label);
  }
</script>

{#if !providers.length}
  <p class="text-sm text-fg-muted">Add a provider under Providers first.</p>
{:else if !intelligence.reports.length}
  <p class="text-sm text-fg-muted">Check some hosts under Overview first: an analysis is about their latest readings.</p>
{:else}
  <form class="space-y-3 rounded-xl border border-line bg-panel p-4" onsubmit={(e) => { e.preventDefault(); review(); }}>
    <div class="grid grid-cols-2 gap-3 max-md:grid-cols-1">
      <div>
        <label class="label" for="ai-provider">Provider</label>
        <select id="ai-provider" class="input h-9 text-sm" value={providerId} onchange={(e) => { chosen = e.currentTarget.value; intelligence.preview = null; }}>
          {#each providers as p (p.id)}<option value={p.id}>{p.name} · {p.model || "no model chosen"}</option>{/each}
        </select>
      </div>
      <div>
        <label class="label" for="ai-preset">Question</label>
        <select id="ai-preset" class="input h-9 text-sm" bind:value={preset} onchange={() => (intelligence.preview = null)}>
          {#each PRESETS as p (p.value)}<option value={p.value}>{p.label}</option>{/each}
        </select>
      </div>
    </div>
    {#if freeText}
      <div>
        <label class="label" for="ai-text">Or ask in your own words</label>
        <textarea id="ai-text" class="input min-h-20 text-sm" maxlength="2000" bind:value={text} oninput={() => (intelligence.preview = null)}></textarea>
        <p class="mt-1 text-xs text-warning">What you type is sent as written. It is checked for secrets and saved names, but no check can catch everything.</p>
      </div>
    {/if}
    <div class="flex gap-2">
      <button type="submit" class="btn-primary" disabled={intelligence.sending}>Review what would be sent</button>
      {#if intelligence.turns.length}<button type="button" class="btn-ghost" onclick={() => (intelligence.turns = [])}>Clear conversation</button>{/if}
    </div>
  </form>
{/if}

{#if intelligence.preview}
  {@const p = intelligence.preview}
  <section class="space-y-3 rounded-xl border border-accent/50 bg-panel p-4" aria-label="Data sharing inspector">
    <h2 class="text-sm font-semibold">Data sharing inspector</h2>
    <dl class="grid grid-cols-[9rem_1fr] gap-x-3 gap-y-1 text-sm">
      <dt class="text-fg-muted">Destination</dt><dd class="break-all font-mono text-xs">{p.destination}</dd>
      <dt class="text-fg-muted">Leaves this computer</dt><dd class={p.external ? "text-warning" : "text-success"}>{p.external ? "Yes. A gateway may also forward it to other model providers." : "No: a model server on this computer."}</dd>
      <dt class="text-fg-muted">Model</dt><dd>{p.model}</dd>
      <dt class="text-fg-muted">Shared</dt><dd>{p.categories.join(", ")}</dd>
      <dt class="text-fg-muted">Size</dt><dd class="tabular-nums">{p.bytes} bytes · tools off</dd>
      <dt class="text-fg-muted">SHA-256</dt><dd class="break-all font-mono text-xs">{p.sha256}</dd>
    </dl>
    <details>
      <summary class="cursor-pointer text-xs text-fg-muted">Which host each reference means (stays on this computer)</summary>
      <ul class="mt-1 text-xs">{#each p.references as [ref, id] (ref)}<li><code>{ref}</code> = {label(id) ?? "?"}</li>{/each}</ul>
    </details>
    <div>
      <p class="label">The request body, exactly as it will be sent (the API key travels in a header and is not shown)</p>
      <pre class="max-h-72 overflow-auto whitespace-pre-wrap break-all rounded-lg border border-line bg-base p-3 font-mono text-xs">{p.payload}</pre>
    </div>
    <div class="flex gap-2">
      <button type="button" class="btn-primary" onclick={() => void intelligence.send(true)}>Approve and send</button>
      <button type="button" class="btn-ghost" onclick={() => (intelligence.preview = null)}>Discard</button>
    </div>
  </section>
{/if}

{#if intelligence.sending}
  <section class="rounded-xl border border-line bg-panel p-4" aria-live="polite">
    <div class="flex items-center gap-3">
      <p class="text-sm text-fg-muted">Waiting for the answer…</p>
      <button type="button" class="btn-ghost ml-auto h-7 px-2 text-xs" onclick={() => void intelligence.cancel()}>Cancel</button>
    </div>
    {#if intelligence.partial}<p class="mt-2 whitespace-pre-wrap text-sm">{intelligence.partial}</p>{/if}
  </section>
{/if}

{#each intelligence.turns.toReversed() as t (t)}
  <article class="rounded-xl border border-line bg-panel p-4">
    <h3 class="text-sm font-medium">{t.question}</h3>
    <p class="text-xs text-fg-muted">{t.provider} · generated by a model, so check it before acting on it</p>
    <p class="mt-2 whitespace-pre-wrap break-words text-sm">{resolveRefs(t.answer, t.references, label)}</p>
  </article>
{/each}
