<script lang="ts">
  import { PROVIDERS, type Profile, type ProviderKind } from "$lib/intelligence";
  import { intelligence } from "$lib/stores/intelligence.svelte";
  import * as api from "$lib/api";
  import { errorMessage } from "$lib/types";

  const providers = $derived(intelligence.settings?.providers ?? []);
  let draft = $state<Profile | null>(null);
  /** Typed here, handed to the backend on save, then cleared. A saved key is never read back into this field. */
  let key = $state("");
  let models = $state<string[]>([]);
  let status = $state("");

  function blank(): Profile {
    const p = PROVIDERS[0];
    return { id: crypto.randomUUID(), name: "My Sub2API", kind: p.kind, api_mode: p.mode, base_url: p.url, model: "", timeout_secs: 90, max_response_tokens: 1500, streaming: true, enabled: true, reviewed: false };
  }
  function edit(p: Profile) {
    draft = { ...p };
    key = "";
    models = [];
    status = "";
  }
  function setKind(kind: ProviderKind) {
    const p = PROVIDERS.find((x) => x.kind === kind)!;
    if (draft) Object.assign(draft, { kind, api_mode: p.mode, base_url: p.url });
  }

  async function save(): Promise<boolean> {
    if (!draft) return false;
    const next = { ...draft };
    await intelligence.save((s) => {
      const at = s.providers.findIndex((p) => p.id === next.id);
      if (at < 0) s.providers.push(next);
      else s.providers[at] = next;
      s.default_provider ??= next.id;
    });
    if (intelligence.error) return false;
    if (key.trim()) await intelligence.setKey(next.id, key);
    key = "";
    return !intelligence.error;
  }

  /** Saves first: the test uses exactly what is saved. */
  async function discover() {
    status = "";
    if (!(await save()) || !draft) return;
    status = "Connecting…";
    try {
      models = await api.intelligence.models(draft.id);
      status = `Connected. ${models.length} model${models.length === 1 ? "" : "s"} offered.`;
    } catch (e) {
      status = `${errorMessage(e)} You can still type a model ID by hand.`;
    }
  }

  async function remove(id: string) {
    await intelligence.save((s) => {
      s.providers = s.providers.filter((p) => p.id !== id);
    });
    if (draft?.id === id) draft = null;
  }
</script>

<div class="flex items-center">
  <p class="text-sm text-fg-muted">Keys are kept in your system keychain, apart from the vault, and are only sent to the address they were entered for.</p>
  <button type="button" class="btn-primary ml-auto shrink-0" onclick={() => edit(blank())}>Add provider</button>
</div>

<ul class="space-y-2">
  {#each providers as p (p.id)}
    <li class="flex flex-wrap items-center gap-3 rounded-xl border border-line bg-panel p-3 text-sm">
      <div class="min-w-0">
        <p class="font-medium">{p.name}{#if !p.enabled}<span class="ml-2 text-xs text-fg-muted">disabled</span>{/if}</p>
        <p class="truncate text-xs text-fg-muted">{p.base_url} · {p.model || "no model"} · {intelligence.view?.has_key[p.id] ? "key saved" : "no key"}</p>
      </div>
      <div class="ml-auto flex gap-1">
        {#if intelligence.settings?.default_provider === p.id}<span class="self-center text-xs text-accent">default</span>
        {:else}<button type="button" class="btn-ghost h-7 px-2 text-xs" onclick={() => void intelligence.save((s) => (s.default_provider = p.id))}>Make default</button>{/if}
        <button type="button" class="btn-ghost h-7 px-2 text-xs" onclick={() => edit(p)}>Edit</button>
        <button type="button" class="btn-ghost h-7 px-2 text-xs text-danger" onclick={() => void remove(p.id)}>Delete</button>
      </div>
    </li>
  {/each}
</ul>

{#if draft}
  <form class="grid grid-cols-2 gap-3 rounded-xl border border-line bg-panel p-4 max-md:grid-cols-1" onsubmit={(e) => { e.preventDefault(); void save().then((ok) => ok && (draft = null)); }}>
    <div><label class="label" for="p-name">Name</label><input id="p-name" class="input h-9 text-sm" bind:value={draft.name} required /></div>
    <div>
      <label class="label" for="p-kind">Type</label>
      <select id="p-kind" class="input h-9 text-sm" value={draft.kind} onchange={(e) => setKind(e.currentTarget.value as ProviderKind)}>
        {#each PROVIDERS as p (p.kind)}<option value={p.kind}>{p.label}</option>{/each}
      </select>
    </div>
    <div>
      <label class="label" for="p-mode">API mode</label>
      <select id="p-mode" class="input h-9 text-sm" bind:value={draft.api_mode}>
        <option value="openai_compatible">OpenAI compatible</option>
        <option value="anthropic">Anthropic</option>
        <option value="gemini">Gemini</option>
      </select>
    </div>
    <div><label class="label" for="p-url">Base URL</label><input id="p-url" class="input h-9 font-mono text-sm" bind:value={draft.base_url} placeholder="https://sub2api.example.com" spellcheck="false" required /></div>
    <div><label class="label" for="p-key">API key</label><input id="p-key" type="password" class="input h-9 font-mono text-sm" bind:value={key} autocomplete="off" placeholder={intelligence.view?.has_key[draft.id] ? "Saved. Type to replace it." : "Not set"} /></div>
    <div>
      <label class="label" for="p-model">Model ID</label>
      <input id="p-model" class="input h-9 font-mono text-sm" bind:value={draft.model} list="p-models" spellcheck="false" />
      <datalist id="p-models">{#each models as m (m)}<option value={m}></option>{/each}</datalist>
    </div>
    <div><label class="label" for="p-timeout">Timeout (seconds)</label><input id="p-timeout" type="number" min="5" max="600" class="input h-9 text-sm" bind:value={draft.timeout_secs} /></div>
    <div><label class="label" for="p-max">Maximum answer tokens</label><input id="p-max" type="number" min="16" max="32000" class="input h-9 text-sm" bind:value={draft.max_response_tokens} /></div>
    <label class="flex items-center gap-2 text-sm"><input type="checkbox" bind:checked={draft.streaming} />Stream the answer</label>
    <label class="flex items-center gap-2 text-sm"><input type="checkbox" bind:checked={draft.enabled} />Enabled</label>
    {#if draft.kind === "sub2api" || draft.kind === "litellm" || draft.kind === "custom" || draft.kind === "openrouter"}
      <p class="col-span-full text-xs text-warning">A gateway, even one you host yourself, may forward requests to outside model providers. It is treated as external.</p>
    {/if}
    <div class="col-span-full flex flex-wrap items-center gap-2">
      <button type="submit" class="btn-primary">Save provider</button>
      <button type="button" class="btn-secondary" disabled={!intelligence.settings?.ai_enabled} onclick={() => void discover()}>Test and list models</button>
      {#if intelligence.view?.has_key[draft.id]}<button type="button" class="btn-ghost" onclick={() => void intelligence.setKey(draft!.id, null)}>Remove key</button>{/if}
      <button type="button" class="btn-ghost" onclick={() => (draft = null)}>Cancel</button>
      <span class="text-xs text-fg-muted" role="status">{status || (intelligence.settings?.ai_enabled ? "" : "Switch AI on under Privacy to test.")}</span>
    </div>
  </form>
{/if}
