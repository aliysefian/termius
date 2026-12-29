<script lang="ts">
  import { byUrgency, RULES, type HealthStatus } from "$lib/intelligence";
  import { intelligence } from "$lib/stores/intelligence.svelte";
  import { ui } from "$lib/stores/ui.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";

  const hosts = $derived(vaultStore.hosts.filter((h) => !h.data?.protocol || h.data.protocol === "ssh"));
  const reports = $derived(byUrgency(intelligence.reports));
  const count = (s: HealthStatus) => reports.filter((r) => r.assessment.status === s).length;
  const name = (id: string) => vaultStore.hostById.get(id)?.data?.label ?? "Removed host";
  const pct = (v: number | null) => (v === null ? "–" : `${Math.round(v)}%`);
  const COLOR: Record<HealthStatus, string> = { healthy: "text-success", warning: "text-warning", critical: "text-danger", offline: "text-danger", unknown: "text-fg-muted" };
  const all = $derived(hosts.length > 0 && hosts.every((h) => intelligence.selected.includes(h.id)));
</script>

<section class="rounded-xl border border-line bg-panel p-4">
  <div class="flex flex-wrap items-center gap-3">
    <h2 class="text-sm font-semibold">Hosts to check</h2>
    <button type="button" class="btn-ghost h-7 px-2 text-xs" onclick={() => (intelligence.selected = all ? [] : hosts.slice(0, 100).map((h) => h.id))}>{all ? "Select none" : "Select all"}</button>
    <button type="button" class="btn-primary ml-auto" disabled={!intelligence.selected.length || intelligence.collecting || !intelligence.settings?.intelligence_enabled} onclick={() => void intelligence.collect()}>
      {intelligence.collecting ? "Checking…" : `Check ${intelligence.selected.length || ""} selected`}
    </button>
  </div>
  <p class="mt-1 text-xs text-fg-muted">Reads each host over SSH with fixed read-only commands: host figures, then container and service counts. It runs when you ask, or in the background if you switch that on below. Nothing is sent to an AI provider.</p>
  <div class="mt-2 flex flex-wrap items-center gap-2 text-xs">
    <label for="m-every" class="text-fg-muted">Check the selected hosts in the background</label>
    <select id="m-every" class="input h-7 w-auto text-xs" value={String(intelligence.settings?.monitor_interval_minutes ?? 0)}
      onchange={(e) => { const every = Number(e.currentTarget.value); const hostIds = [...intelligence.selected]; void intelligence.save((s) => { s.monitor_interval_minutes = every; if (hostIds.length) s.monitored_hosts = hostIds; }); }}>
      <option value="0">Off</option><option value="15">Every 15 minutes</option><option value="60">Every hour</option><option value="360">Every 6 hours</option>
    </select>
    {#if intelligence.settings?.monitor_interval_minutes}<span class="text-fg-muted" role="status">{intelligence.settings.monitored_hosts.length} host(s), only while SSHVault is open and unlocked</span>{/if}
  </div>
  {#if !intelligence.settings?.intelligence_enabled}<p class="mt-2 text-xs text-warning">Infrastructure Intelligence is switched off under Privacy.</p>{/if}
  <div class="mt-3 grid max-h-48 grid-cols-3 gap-1 overflow-auto max-md:grid-cols-2">
    {#each hosts as h (h.id)}
      <label class="flex items-center gap-2 truncate text-sm"><input type="checkbox" value={h.id} bind:group={intelligence.selected} />{h.data?.label}</label>
    {:else}
      <p class="text-sm text-fg-muted">Add an SSH host first.</p>
    {/each}
  </div>
</section>

{#if reports.length}
  <p class="text-sm" role="status">
    <span class="text-danger">{count("critical") + count("offline")} need attention</span> · <span class="text-warning">{count("warning")} with warnings</span> ·
    <span class="text-success">{count("healthy")} healthy</span> · <span class="text-fg-muted">{count("unknown")} unknown</span>
    <button type="button" class="btn-ghost ml-2 h-6 px-2 text-xs" onclick={() => (ui.view = "topology")}>Show on the topology map</button>
  </p>
  <ul class="space-y-2">
    {#each reports as r (r.host_id)}
      <li class="rounded-xl border border-line bg-panel p-4">
        <div class="flex flex-wrap items-baseline gap-x-3">
          <h3 class="font-medium">{name(r.host_id)}</h3>
          <span class="text-sm capitalize {COLOR[r.assessment.status]}">{r.assessment.status}</span>
          {#if r.assessment.score !== null}<span class="text-xs tabular-nums text-fg-muted">score {r.assessment.score}/100</span>{/if}
          <span class="ml-auto text-xs tabular-nums text-fg-muted">CPU {pct(r.facts.cpu)} · memory {pct(r.facts.memory)} · fullest disk {pct(r.facts.disk)} · {new Date(r.collected_at_ms).toLocaleTimeString()}</span>
        </div>
        {#if r.facts.containers || r.facts.services}
          <p class="mt-1 text-xs tabular-nums text-fg-muted">
            {#if r.facts.containers}Containers: {r.facts.containers.running} of {r.facts.containers.total} running, {r.facts.containers.failing} unhealthy. {/if}
            {#if r.facts.services}Services: {r.facts.services.running} running, {r.facts.services.failing} failed.{/if}
          </p>
        {/if}
        {#if r.error}<p class="mt-1 text-xs text-danger">{r.error}</p>{/if}
        {#each r.assessment.findings as f, i (f.rule)}
          <p class="mt-2 text-sm">
            <span class={f.severity === "critical" ? "text-danger" : "text-warning"}>{RULES[f.rule] ?? f.rule}</span>
            {#if f.observed !== null && f.threshold !== null}<span class="text-xs tabular-nums text-fg-muted">({Math.round(f.observed)}, limit {f.threshold})</span>{/if}
            <span class="text-fg-muted">{r.investigations[i]}</span>
          </p>
        {/each}
      </li>
    {/each}
  </ul>
{/if}
