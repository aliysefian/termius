<script lang="ts">
  import { ALWAYS_BLOCKED, type PrivacyProfile, type Settings, type SharedKey } from "$lib/intelligence";
  import { intelligence } from "$lib/stores/intelligence.svelte";

  const s = $derived(intelligence.settings!);
  const ai = $derived(intelligence.view?.ai_available ?? false);
  const save = (change: (s: Settings) => void) => void intelligence.save(change);
  const PROFILES: { id: PrivacyProfile; label: string; text: string }[] = [
    { id: "strict", label: "Strict", text: "Host status and which rules fired. No figures." },
    { id: "infrastructure_health", label: "Infrastructure Health", text: "Also CPU, memory, disk and load rounded to 5%, and container and service counts." },
    { id: "custom", label: "Custom Restricted", text: "Choose among the same categories." },
  ];
  const SHARED: { key: SharedKey; label: string }[] = [
    { key: "cpu", label: "CPU" },
    { key: "memory", label: "Memory and swap" },
    { key: "disk", label: "Disk use" },
    { key: "load", label: "Load" },
    { key: "containers", label: "Container counts" },
    { key: "services", label: "Service counts" },
    { key: "findings", label: "Rule findings" },
  ];
  type Flag = "history_enabled" | "intelligence_enabled" | "ai_enabled" | "external_ai_enabled" | "approve_every_request" | "allow_free_text";
  const SWITCHES: { key: Flag; label: string; text: string; ai?: boolean; needsAi?: boolean }[] = [
    { key: "intelligence_enabled", label: "Infrastructure Intelligence", text: "Local health checks and rules. Works without AI." },
    { key: "history_enabled", label: "Keep history", text: "Save each check, encrypted with your vault key, for the timeline and growth rules." },
    { key: "ai_enabled", label: "Enable AI", text: "Off: no provider is contacted, and switching off cancels anything running.", ai: true },
    { key: "external_ai_enabled", label: "Enable external AI", text: "Allow providers that are not a model server on this computer.", ai: true, needsAi: true },
    { key: "approve_every_request", label: "Approve every request", text: "The first request to a new external provider always needs approval.", ai: true, needsAi: true },
    { key: "allow_free_text", label: "Allow free-text questions", text: "Otherwise only the built-in questions can be sent.", ai: true, needsAi: true },
  ];
</script>

<section class="space-y-3 rounded-xl border border-line bg-panel p-4">
  {#each SWITCHES.filter((w) => ai || !w.ai) as w (w.key)}
    <label class="flex items-start gap-3 text-sm {w.needsAi && !s.ai_enabled ? 'opacity-50' : ''}">
      <input type="checkbox" class="mt-1" checked={s[w.key]} disabled={w.needsAi && !s.ai_enabled} onchange={(e) => { const on = e.currentTarget.checked; save((n) => (n[w.key] = on)); }} />
      <span><span class="font-medium">{w.label}</span><span class="block text-xs text-fg-muted">{w.text}</span></span>
    </label>
  {/each}
</section>

{#if ai}
<fieldset class="space-y-2 rounded-xl border border-line bg-panel p-4">
  <legend class="px-1 text-sm font-semibold">Privacy profile</legend>
  {#each PROFILES as p (p.id)}
    <label class="flex items-start gap-3 text-sm">
      <input type="radio" class="mt-1" name="privacy-profile" checked={s.privacy_profile === p.id} onchange={() => save((n) => (n.privacy_profile = p.id))} />
      <span><span class="font-medium">{p.label}</span><span class="block text-xs text-fg-muted">{p.text}</span></span>
    </label>
  {/each}
  {#if s.privacy_profile === "custom"}
    <div class="flex flex-wrap gap-4 pl-6 text-sm">
      {#each SHARED as c (c.key)}
        <label class="flex items-center gap-2"><input type="checkbox" checked={s.custom_shared[c.key]} onchange={(e) => { const on = e.currentTarget.checked; save((n) => (n.custom_shared[c.key] = on)); }} />{c.label}</label>
      {/each}
    </div>
  {/if}
</fieldset>

<section class="rounded-xl border border-line bg-panel p-4">
  <h2 class="text-sm font-semibold">Permanently blocked</h2>
  <p class="text-xs text-fg-muted">There is no setting that shares these.</p>
  <ul class="mt-2 list-disc pl-5 text-sm">{#each ALWAYS_BLOCKED as b (b)}<li>{b}</li>{/each}</ul>
</section>
{/if}

<section class="grid grid-cols-3 gap-3 rounded-xl border border-line bg-panel p-4 max-md:grid-cols-1">
  {#if ai}
  <div><label class="label" for="l-rate">Requests per minute</label><input id="l-rate" type="number" min="1" max="60" class="input h-9 text-sm" value={s.requests_per_minute} onchange={(e) => { const v = Number(e.currentTarget.value) || 6; save((n) => (n.requests_per_minute = v)); }} /></div>
  <div><label class="label" for="l-budget">Daily token budget</label><input id="l-budget" type="number" min="0" class="input h-9 text-sm" placeholder="No limit" value={s.daily_token_budget ?? ""} onchange={(e) => { const v = e.currentTarget.value === "" ? null : Math.max(0, Math.floor(Number(e.currentTarget.value))); save((n) => (n.daily_token_budget = v)); }} /></div>
  <div><label class="label" for="l-keep">Keep activity (days)</label><input id="l-keep" type="number" min="1" max="365" class="input h-9 text-sm" value={s.audit_retention_days} onchange={(e) => { const v = Number(e.currentTarget.value) || 30; save((n) => (n.audit_retention_days = v)); }} /></div>
  {/if}
  <div><label class="label" for="l-hist">Keep history (days)</label><input id="l-hist" type="number" min="1" max="90" class="input h-9 text-sm" value={s.history_retention_days} onchange={(e) => { const v = Number(e.currentTarget.value) || 7; save((n) => (n.history_retention_days = v)); }} /></div>
  {#if ai}<p class="col-span-full text-xs text-fg-muted">The token budget counts only what providers report, by UTC day. A provider that reports nothing is not limited by it.</p>{/if}
</section>
