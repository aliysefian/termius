<script lang="ts">
  import { FileSearch, Loader2, Plus, RefreshCw, ShieldCheck } from "lucide-svelte";
  import { onMount } from "svelte";
  import EmptyState from "../../EmptyState.svelte";
  import Badge from "../../Badge.svelte";
  import FimHostDetail from "./FimHostDetail.svelte";
  import FimWizard from "./FimWizard.svelte";
  import { categoryCoverage } from "$lib/fim/coverage";
  import { COVERAGE_LABEL, COVERAGE_TONE, ago } from "$lib/fim/labels";
  import { isOpen } from "$lib/fim/events";
  import { fim } from "$lib/stores/fim.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";

  let { now }: { now: number } = $props();
  let wizard = $state(false);
  let picked = $state<string | null>(null);

  onMount(() => {
    if (!fim.loaded) void fim.load();
  });

  const st = $derived(fim.data);
  const hostIds = $derived([...new Set(st.policies.map((p) => p.hostId))].sort((a, b) => hostName(a).localeCompare(hostName(b))));
  const hostName = (id: string) => vaultStore.hostById.get(id)?.data?.label ?? "Removed host";
  const serverOf = (id: string) => vaultStore.hostById.get(id)?.data?.server?.name;
  const current = $derived(picked && hostIds.includes(picked) ? picked : (hostIds[0] ?? null));
  const open = $derived(st.events.filter(isOpen));
  const active = $derived(st.policies.filter((p) => p.enabled));
  const protectedPaths = $derived(st.policies.reduce((n, p) => n + Object.keys(st.baselines[p.id]?.approved?.entries ?? {}).length, 0));
  const lastOk = $derived(Math.max(0, ...st.policies.map((p) => st.scans[p.id]?.lastCompleteAt ?? 0)));
  const cards = $derived([
    { label: "Monitored hosts", value: String(hostIds.length) },
    { label: "Active policies", value: String(active.length) },
    { label: "Protected paths", value: String(protectedPaths) },
    { label: "Open changes", value: String(open.length), warn: open.length > 0 },
    { label: "Critical alerts", value: String(open.filter((e) => e.severity === "critical").length), warn: open.some((e) => e.severity === "critical") },
    { label: "Last complete scan", value: lastOk ? ago(lastOk, now) : "never" },
  ]);
  const scanAll = () => st.policies.filter((p) => p.enabled && st.baselines[p.id]?.approved).forEach((p) => void fim.scan(p.id));
  const covered = (id: string) => categoryCoverage(st, id, now).filter((c) => c.status !== "not_applicable");
</script>

<div class="space-y-3" data-testid="fim">
  <div class="flex flex-wrap items-center gap-3">
    <div class="min-w-0 flex-1">
      <h2 class="flex items-center gap-2 text-[1rem] font-semibold"><ShieldCheck size={17} class="text-accent" aria-hidden="true" /> File Integrity</h2>
      <p class="text-xs text-fg-muted">Monitor critical system files and detect unexpected changes. Checks run while SSHVault is open and unlocked.</p>
    </div>
    {#if hostIds.length}<button class="btn-secondary h-8 py-0 text-xs" onclick={scanAll} disabled={fim.running.size > 0}>{#if fim.running.size}<Loader2 size={13} class="animate-spin" />{:else}<RefreshCw size={13} />{/if} Scan all</button>{/if}
    <button class="btn-primary h-8 py-0 text-xs" onclick={() => (wizard = true)}><Plus size={13} /> Set up protection</button>
  </div>

  <div class="grid grid-cols-3 gap-2 xl:grid-cols-6" role="group" aria-label="File Integrity summary">
    {#each cards as c (c.label)}
      <div class="rounded-[10px] border border-line bg-panel px-3 py-2">
        <div class="truncate text-[11px] text-fg-muted">{c.label}</div>
        <div class="text-lg font-semibold leading-6 tabular-nums {c.warn ? 'text-danger' : ''}">{c.value}</div>
      </div>
    {/each}
  </div>

  {#if !fim.loaded}
    <p class="text-xs text-fg-muted">Loading…</p>
  {:else if hostIds.length === 0}
    <EmptyState icon={FileSearch} text="Nothing is protected yet. SSHVault looks at a host, suggests which files matter on it, and watches the ones you approve.">
      <button class="btn-primary mt-3" onclick={() => (wizard = true)}><Plus size={14} /> Set up protection</button>
    </EmptyState>
  {:else}
    <div class="grid gap-3 lg:grid-cols-[minmax(14rem,18rem)_minmax(0,1fr)]">
      <section class="space-y-1.5" aria-label="Protected hosts">
        <h3 class="text-xs font-semibold uppercase tracking-wide text-fg-muted">Protected hosts</h3>
        {#each hostIds as id (id)}
          {@const cov = covered(id)}
          {@const worst = cov.some((c) => c.status === "partial" || c.status === "requires_permission" || c.status === "unknown") }
          {@const opens = open.filter((e) => e.hostId === id).length}
          <button class="w-full rounded-lg border px-3 py-2 text-left hover:bg-panel-hover {current === id ? 'border-accent/60 bg-accent/10' : 'border-line bg-panel'}" aria-pressed={current === id} onclick={() => (picked = id)}>
            <div class="flex items-center gap-2">
              <span class="min-w-0 flex-1 truncate text-sm font-medium">{hostName(id)}</span>
              {#if opens}<Badge tone="danger">{opens} open</Badge>{/if}
            </div>
            {#if serverOf(id)}<div class="truncate text-[11px] text-fg-muted">on {serverOf(id)}</div>{/if}
            <div class="mt-1 flex flex-wrap gap-1">
              {#each cov.slice(0, 4) as c (c.category)}<Badge tone={COVERAGE_TONE[c.status]}>{COVERAGE_LABEL[c.status]}</Badge>{/each}
              {#if worst && !cov.some((c) => c.status === "protected")}<span class="sr-only">Needs attention</span>{/if}
            </div>
          </button>
        {/each}
      </section>
      {#if current}{#key current}<FimHostDetail hostId={current} {now} />{/key}{/if}
    </div>
  {/if}
</div>

{#if wizard}<FimWizard onclose={() => (wizard = false)} onfinish={(id) => { picked = id; wizard = false; }} />{/if}
