<script lang="ts">
  import { Check, ChevronDown, ChevronRight, Loader2, Play, Plus, Trash2 } from "lucide-svelte";
  import Badge from "../../Badge.svelte";
  import { AUTH_LABEL, authKind } from "$lib/accounts";
  import { categoryCoverage, policyCoverage } from "$lib/fim/coverage";
  import { pathStatuses } from "$lib/fim/engine";
  import { isOpen, kindText, SEVERITY_RANK } from "$lib/fim/events";
  import { CHANGE_LABEL, COVERAGE_LABEL, COVERAGE_TONE, EVENT_LABEL, PATH_LABEL, PATH_TONE, SEV_LABEL, SEV_TONE, ago } from "$lib/fim/labels";
  import { DEFAULT_LIMITS, type Entry, type FimEvent, type Policy } from "$lib/fim/model";
  import { checkPath } from "$lib/fim/scan";
  import { MAX_INTERVAL, MIN_INTERVAL, categoryName, clampInterval } from "$lib/fim/templates";
  import { fim } from "$lib/stores/fim.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";
  import type { FimSeverity } from "$lib/fim/model";

  const SEVS: FimSeverity[] = ["critical", "high", "medium", "low"];
  let { hostId, now }: { hostId: string; now: number } = $props();
  const st = $derived(fim.data);
  const host = $derived(vaultStore.hostById.get(hostId)?.data);
  const ident = $derived.by(() => {
    const id = vaultStore.effectiveIdentity(host);
    return id ? vaultStore.identityById.get(id)?.data : undefined;
  });
  const policies = $derived(st.policies.filter((p) => p.hostId === hostId));
  const coverage = $derived(categoryCoverage(st, hostId, now));
  const events = $derived(st.events.filter((e) => e.hostId === hostId).sort((a, b) => Number(isOpen(b)) - Number(isOpen(a)) || SEVERITY_RANK[a.severity] - SEVERITY_RANK[b.severity] || b.firstDetectedAt - a.firstDetectedAt));
  let showPaths = $state<Record<string, boolean>>({});
  let openEvent = $state<string | null>(null);

  // A custom path: a file or folder the person names, with its own limits. Nothing outside the scan limits is read.
  let adding = $state(false);
  let cPath = $state("");
  let cDir = $state(false);
  let cRecursive = $state(false);
  let cDepth = $state(2);
  let cExclude = $state("");
  let cSeverity = $state<FimSeverity>("high");
  let cInterval = $state(300);
  let cBroadOk = $state(false);
  const candidate = $derived({ path: cPath.trim(), kind: cDir ? ("dir" as const) : ("file" as const), recursive: cDir && cRecursive, depth: cDir && cRecursive ? cDepth : 1, include: [], exclude: cExclude.split(",").map((x) => x.trim()).filter(Boolean), custom: true });
  const check = $derived(cPath.trim() ? checkPath(candidate) : { error: null, broad: null });

  function addCustom() {
    if (check.error || !cPath.trim() || (check.broad && !cBroadOk)) return;
    const p: Policy = {
      id: fim.newId(), hostId, ...(host?.server ? { serverId: host.server.id } : {}), name: `Custom: ${cPath.trim()}`, category: "custom", customized: true, severity: cSeverity,
      intervalSecs: clampInterval(cInterval), checks: { hash: true, size: true, mode: true, owner: true }, paths: [candidate], limits: { ...DEFAULT_LIMITS }, enabled: true, createdAt: Date.now(),
    };
    fim.update(p);
    void fim.recapture(p.id);
    adding = false;
    cPath = "";
    cBroadOk = false;
  }

  const entryText = (e: Entry | null) => (e ? [e.type, e.mode ? `mode ${e.mode}` : "", e.uid !== null ? `owner ${e.uid}:${e.gid}` : "", e.size !== null ? `${e.size} bytes` : "", e.sha256 ? `sha256 ${e.sha256.slice(0, 16)}…` : e.target ? `→ ${e.target}` : ""].filter(Boolean).join(" · ") : "not there");
  const at = (ms: number | null) => (ms ? new Date(ms).toLocaleString() : "—");
  const statuses = (p: Policy) => pathStatuses(st, p);
  /** What the approved baseline lists, or, before there is one, what the policy was set to look at. */
  const pathsOf = (p: Policy) => {
    const e = st.baselines[p.id]?.approved?.entries;
    return e && Object.keys(e).length ? Object.keys(e) : p.paths.map((x) => x.path);
  };
</script>

<section class="min-w-0 space-y-3" aria-label="Host protection">
  <div class="rounded-xl border border-line bg-panel p-3">
    <div class="flex flex-wrap items-center gap-2">
      <h3 class="min-w-0 flex-1 truncate text-sm font-semibold">{host?.label ?? "Removed host"}</h3>
      {#if ident}<span class="text-xs text-fg-muted" title="The connection that scans. SSHVault never switches to another account.">scans as {ident.username} · {AUTH_LABEL[authKind(ident)]}</span>{/if}
    </div>
    {#if st.envs[hostId]}
      {@const e = st.envs[hostId]}
      <p class="mt-0.5 text-xs text-fg-muted">{e.os.pretty || e.kernel || "Unknown system"} · checked {ago(e.at, now)}{#if e.uid !== null && e.uid !== 0} · this account is not root, so some files may be unreadable{/if}</p>
    {/if}

    <h4 class="mb-1 mt-3 text-[11px] font-semibold uppercase tracking-wide text-fg-muted">Protection overview</h4>
    <ul class="divide-y divide-line">
      {#each coverage as c (c.category)}
        <li class="flex items-center gap-2 py-1.5 text-sm">
          <span class="min-w-0 flex-1 truncate">{categoryName(c.category)}</span>
          <span class="hidden min-w-0 truncate text-xs text-fg-muted sm:block" title={c.detail}>{c.detail}</span>
          <Badge tone={COVERAGE_TONE[c.status]}>{COVERAGE_LABEL[c.status]}</Badge>
        </li>
      {/each}
    </ul>
    <p class="mt-2 text-[11px] text-fg-muted">This says whether the watched files match what you approved. It is not a score of the server's security.</p>
  </div>

  <div class="rounded-xl border border-line bg-panel p-3">
    <div class="flex items-center gap-2">
      <h4 class="min-w-0 flex-1 text-[11px] font-semibold uppercase tracking-wide text-fg-muted">Policies and protected paths</h4>
      <button class="btn-secondary h-7 py-0 text-xs" onclick={() => (adding = !adding)}><Plus size={12} /> Add custom path</button>
    </div>
    {#if adding}
      <form class="mt-2 grid gap-2 rounded-md border border-line bg-base p-3 text-xs sm:grid-cols-2" onsubmit={(e) => { e.preventDefault(); addCustom(); }}>
        <div class="sm:col-span-2"><label class="label" for="c-path">Path on the host</label><input id="c-path" class="input h-8 text-xs" bind:value={cPath} placeholder="/etc/myapp/config.yml" /></div>
        <label class="flex items-center gap-2"><input type="checkbox" class="accent-input" bind:checked={cDir} /> It is a folder</label>
        <label class="flex items-center gap-2 {cDir ? '' : 'opacity-50'}"><input type="checkbox" class="accent-input" bind:checked={cRecursive} disabled={!cDir} /> Look inside folders below it (depth <input class="input h-6 w-12 py-0 text-xs" type="number" min="1" max="8" bind:value={cDepth} disabled={!cDir || !cRecursive} />)</label>
        <div><label class="label" for="c-ex">Leave out (file names, comma-separated)</label><input id="c-ex" class="input h-8 text-xs" bind:value={cExclude} placeholder="*.log, *.swp" /></div>
        <div class="grid grid-cols-2 gap-2">
          <div><label class="label" for="c-sev">Severity</label><select id="c-sev" class="input h-8 py-0 text-xs" bind:value={cSeverity}>{#each SEVS as s (s)}<option value={s}>{SEV_LABEL[s]}</option>{/each}</select></div>
          <div><label class="label" for="c-int">Every (seconds)</label><input id="c-int" class="input h-8 text-xs" type="number" min={MIN_INTERVAL} max={MAX_INTERVAL} bind:value={cInterval} /></div>
        </div>
        {#if check.error}<p class="sm:col-span-2 text-danger" role="alert">{check.error}</p>{/if}
        {#if check.broad}<label class="sm:col-span-2 flex items-start gap-2 text-warning"><input type="checkbox" class="accent-input mt-0.5" bind:checked={cBroadOk} />{check.broad} I understand and want it anyway.</label>{/if}
        <p class="sm:col-span-2 text-fg-muted">Limits: {DEFAULT_LIMITS.maxFiles} files, {DEFAULT_LIMITS.maxFileMb} MB per file hashed, {DEFAULT_LIMITS.maxSeconds} s. It is read-only: only the digest and details leave the host, never the content. A baseline is made for you to approve.</p>
        <div class="sm:col-span-2 flex gap-2"><button class="btn-primary py-1 text-xs" disabled={!cPath.trim() || !!check.error || (!!check.broad && !cBroadOk)}>Add and read it</button><button type="button" class="btn-ghost py-1 text-xs" onclick={() => (adding = false)}>Cancel</button></div>
      </form>
    {/if}

    <ul class="mt-2 space-y-2">
      {#each policies as p (p.id)}
        {@const set = st.baselines[p.id]}
        {@const cov = policyCoverage(p, set, st.scans[p.id], now)}
        {@const sts = statuses(p)}
        <li class="rounded-lg border border-line bg-base">
          <div class="flex flex-wrap items-center gap-2 px-3 py-2">
            <button class="icon-btn h-6 w-6" aria-label="{showPaths[p.id] ? 'Hide' : 'Show'} paths of {p.name}" aria-expanded={!!showPaths[p.id]} onclick={() => (showPaths[p.id] = !showPaths[p.id])}>{#if showPaths[p.id]}<ChevronDown size={14} />{:else}<ChevronRight size={14} />{/if}</button>
            <span class="min-w-0 flex-1 truncate text-sm font-medium" title={p.name}>{p.name}</span>
            <Badge tone={SEV_TONE[p.severity]}>{SEV_LABEL[p.severity]}</Badge>
            <Badge tone={COVERAGE_TONE[cov.status]}>{COVERAGE_LABEL[cov.status]}</Badge>
            {#if Object.values(sts).includes("changed")}<Badge tone="danger">Changed</Badge>{/if}
            <span class="text-[11px] text-fg-muted">every {Math.round(p.intervalSecs / 60)} min · {st.scans[p.id] ? `scanned ${ago(st.scans[p.id].at, now)}` : "not scanned"}</span>
            <button class="icon-btn h-7 w-7" title="Scan now" aria-label="Scan {p.name} now" disabled={!set?.approved || fim.running.has(p.id)} onclick={() => fim.scan(p.id)}>{#if fim.running.has(p.id)}<Loader2 size={13} class="animate-spin" />{:else}<Play size={13} />{/if}</button>
            <label class="flex items-center gap-1 text-xs"><input type="checkbox" class="accent-input" checked={p.enabled} onchange={(e) => fim.setEnabled(p.id, e.currentTarget.checked)} /> On</label>
            <button class="icon-btn h-7 w-7 hover:text-danger" title="Stop watching (history is kept)" aria-label="Remove {p.name}" onclick={() => fim.remove(p.id)}><Trash2 size={13} /></button>
          </div>
          {#if set?.candidate}
            <div class="mx-3 mb-2 rounded-md border border-accent/40 bg-accent/10 p-2 text-xs">
              <p><strong>Baseline waiting for your review.</strong> {Object.keys(set.candidate.entries).length} path{Object.keys(set.candidate.entries).length === 1 ? "" : "s"} read{#if Object.keys(set.candidate.gaps).length}, {Object.keys(set.candidate.gaps).length} not fully ({Object.values(set.candidate.gaps)[0]}){/if}. Approving says these files are as they should be; nothing is watched until you do.</p>
              <div class="mt-1.5 flex gap-2"><button class="btn-primary py-0.5 text-xs" onclick={() => fim.approve(p.id)}><Check size={12} /> Approve baseline</button><button class="btn-ghost py-0.5 text-xs" onclick={() => fim.discardCandidate(p.id)}>Discard</button></div>
            </div>
          {:else if !set?.approved}
            <p class="mx-3 mb-2 text-xs text-fg-muted">No baseline yet. <button class="text-accent hover:underline" onclick={() => fim.recapture(p.id)}>Read the files to make one</button></p>
          {/if}
          {#if showPaths[p.id]}
            <ul class="border-t border-line px-3 py-1.5 text-xs">
              {#each pathsOf(p) as path (path)}
                <li class="flex items-center gap-2 py-0.5"><span class="min-w-0 flex-1 truncate font-mono" title={path}>{path}</span>{#if set?.approved?.gaps[path]}<span class="truncate text-[11px] text-warning" title={set.approved.gaps[path]}>{set.approved.gaps[path]}</span>{/if}<Badge tone={PATH_TONE[sts[path] ?? "unknown"]}>{PATH_LABEL[sts[path] ?? "unknown"]}</Badge></li>
              {/each}
            </ul>
            {#if set?.approved}<p class="border-t border-line px-3 py-1.5 text-[11px] text-fg-muted">Baseline v{set.approved.version} approved {at(set.approved.approvedAt)}{#if set.history.length} · {set.history.length} earlier version{set.history.length === 1 ? "" : "s"} kept{/if}. <button class="text-accent hover:underline" onclick={() => fim.recapture(p.id)}>Review a new baseline</button></p>{/if}
          {/if}
        </li>
      {/each}
    </ul>
  </div>

  <div class="rounded-xl border border-line bg-panel p-3">
    <h4 class="mb-1 text-[11px] font-semibold uppercase tracking-wide text-fg-muted">Recent changes</h4>
    {#if events.length === 0}
      <p class="py-3 text-center text-xs text-fg-muted">No changes detected on this host.</p>
    {:else}
      <ul class="divide-y divide-line">
        {#each events.slice(0, 50) as e (e.id)}
          {@render eventRow(e)}
        {/each}
      </ul>
    {/if}
  </div>
</section>

{#snippet eventRow(e: FimEvent)}
  <li class="py-1.5 text-sm">
    <div class="flex flex-wrap items-center gap-2">
      <Badge tone={SEV_TONE[e.severity]}>{SEV_LABEL[e.severity]}</Badge>
      <button class="min-w-0 flex-1 truncate text-left font-mono text-xs hover:underline" aria-expanded={openEvent === e.id} onclick={() => (openEvent = openEvent === e.id ? null : e.id)} title={e.path}>{e.path}</button>
      <span class="text-xs text-fg-muted">{e.kinds.map(kindText).join(", ")}</span>
      <Badge tone={e.state === "open" ? "danger" : e.state === "acknowledged" ? "warning" : "neutral"}>{EVENT_LABEL[e.state]}</Badge>
      {#if e.state === "open"}<button class="btn-ghost py-0 text-xs" onclick={() => fim.acknowledge(e.id)}>Acknowledge</button>{/if}
      {#if e.state !== "resolved"}<button class="btn-ghost py-0 text-xs" onclick={() => fim.resolve(e.id)}>Resolve</button>{/if}
    </div>
    {#if openEvent === e.id}
      <div class="mt-1.5 grid gap-2 rounded-md bg-base p-2 text-xs sm:grid-cols-2">
        <div><div class="font-medium text-fg-muted">Approved baseline</div><div class="break-words font-mono">{entryText(e.before)}</div></div>
        <div><div class="font-medium text-fg-muted">Latest scan</div><div class="break-words font-mono">{entryText(e.after)}</div></div>
        <p class="sm:col-span-2 text-fg-muted">{e.kinds.map((k) => CHANGE_LABEL[k]).join(" · ")}. Changed between {at(e.lastUnchangedAt)} (last matched the baseline) and {at(e.firstDetectedAt)} (detected); seen {e.seen} time{e.seen === 1 ? "" : "s"}. Actor unknown: a scan cannot tell who made the change. Acknowledging or resolving does not change the baseline.</p>
      </div>
    {/if}
  </li>
{/snippet}
