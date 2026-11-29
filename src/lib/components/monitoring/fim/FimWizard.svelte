<script lang="ts">
  import { AlertTriangle, Check, ChevronDown, ChevronRight, Loader2, Search } from "lucide-svelte";
  import Badge from "../../Badge.svelte";
  import Modal from "../../Modal.svelte";
  import { AUTH_LABEL, accountName, authKind } from "$lib/accounts";
  import { REC_LABEL, REC_TONE, SEV_LABEL, SEV_TONE, DETECT_LABEL } from "$lib/fim/labels";
  import type { CategoryId, ProfileId } from "$lib/fim/model";
  import { summarize, type Recommendation } from "$lib/fim/recommend";
  import { PROFILES, categoryName } from "$lib/fim/templates";
  import { serverGroups } from "$lib/servers";
  import { fim } from "$lib/stores/fim.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";

  let { onclose, onfinish }: { onclose: () => void; onfinish: (hostId: string) => void } = $props();

  type Step = "hosts" | "detect" | "profile" | "review" | "baselines";
  const STEPS: { id: Step; label: string }[] = [
    { id: "hosts", label: "Hosts" },
    { id: "detect", label: "Detect" },
    { id: "profile", label: "Protection" },
    { id: "review", label: "Review" },
    { id: "baselines", label: "Baselines" },
  ];
  let step = $state<Step>("hosts");
  let query = $state("");
  let selected = $state<string[]>([]);
  let profile = $state<ProfileId>("recommended");
  /** Categories the person switched on or off for a host, over the profile's. */
  let overrides = $state<Record<string, Partial<Record<CategoryId, boolean>>>>({});
  let expanded = $state<Record<string, boolean>>({});
  let errors = $state<Record<string, string>>({});
  let busy = $state(false);
  let madeIds = $state<string[]>([]);

  const ssh = $derived(vaultStore.hosts.filter((h) => h.data && !h.deleted && (!h.data.protocol || h.data.protocol === "ssh")));
  const matches = $derived(ssh.filter((h) => !query.trim() || [h.data!.label, h.data!.hostname, h.data!.group, h.data!.server?.name ?? ""].some((s) => s.toLowerCase().includes(query.trim().toLowerCase()))));
  const servers = $derived(serverGroups(vaultStore.hosts));
  const identityOf = (id: string) => {
    const h = vaultStore.hostById.get(id)?.data;
    const i = vaultStore.effectiveIdentity(h);
    return i ? vaultStore.identityById.get(i)?.data : undefined;
  };
  const name = (id: string) => vaultStore.hostById.get(id)?.data?.label ?? "host";
  const toggle = (id: string) => (selected = selected.includes(id) ? selected.filter((x) => x !== id) : [...selected, id]);
  // The accounts of a server are listed together, but each is chosen on its own: nothing picks one for you.
  const rows = $derived(
    matches.reduce<{ key: string; title: string | null; hosts: typeof matches }[]>((acc, h) => {
      const sid = h.data!.server?.id;
      const g = sid ? servers.get(sid) : undefined;
      const key = g && g.members.length > 1 ? `s:${g.id}` : `h:${h.id}`;
      const row = acc.find((r) => r.key === key);
      if (row) row.hosts.push(h);
      else acc.push({ key, title: key.startsWith("s:") ? g!.name : null, hosts: [h] });
      return acc;
    }, []),
  );

  async function detect() {
    step = "detect";
    errors = {};
    busy = true;
    await Promise.all(
      selected.map(async (id) => {
        const r = await fim.probe(id);
        if ("error" in r) errors = { ...errors, [id]: r.error };
      }),
    );
    busy = false;
  }

  const recs = (id: string): Recommendation[] =>
    fim.recommendations(id, profile).map((r) => {
      const o = overrides[id]?.[r.category];
      return o === undefined ? r : { ...r, included: o };
    });
  const actionable = (r: Recommendation) => r.status === "recommended" || r.status === "requires_permission" || r.status === "partially_protected";
  const chosen = (id: string) => recs(id).filter((r) => r.included && actionable(r));
  const totals = $derived(selected.map((id) => summarize(recs(id))).reduce((a, s) => ({ categories: a.categories + s.categories, detected: a.detected + s.detected, accessible: a.accessible + s.accessible, needPermission: a.needPermission + s.needPermission }), { categories: 0, detected: 0, accessible: 0, needPermission: 0 }));
  const probed = $derived(selected.filter((id) => fim.data.envs[id]));

  async function create() {
    busy = true;
    const ids: string[] = [];
    for (const id of selected) {
      const made = await fim.createPolicies(id, chosen(id));
      ids.push(...made.map((p) => p.id));
    }
    madeIds = ids;
    busy = false;
    step = "baselines";
  }
  const policiesMade = $derived(fim.data.policies.filter((p) => madeIds.includes(p.id)));
  const pending = $derived(policiesMade.filter((p) => fim.data.baselines[p.id]?.candidate));
</script>

<Modal title="Set up File Integrity" {onclose} width="max-w-3xl">
  <ol class="mb-3 flex flex-wrap gap-1 text-xs" aria-label="Steps">
    {#each STEPS as s, i (s.id)}
      <li class="rounded-full px-2.5 py-0.5 {step === s.id ? 'bg-accent text-white' : 'bg-base text-fg-muted'}" aria-current={step === s.id ? "step" : undefined}>{i + 1}. {s.label}</li>
    {/each}
  </ol>

  {#if step === "hosts"}
    <p class="mb-2 text-xs text-fg-muted">Choose the connections to protect. Each is scanned with its own account and nothing switches to another one, so a server with several accounts lists each of them.</p>
    <div class="relative mb-2"><Search size={14} class="pointer-events-none absolute left-2.5 top-2.5 text-fg-muted" /><input class="input h-9 pl-8 text-sm" placeholder="Search hosts" aria-label="Search hosts" bind:value={query} /></div>
    <div class="max-h-80 space-y-1 overflow-auto" role="group" aria-label="Hosts">
      {#each rows as r (r.key)}
        {#if r.title}<div class="px-1 pt-1.5 text-xs font-medium text-fg-muted">{r.title} · {r.hosts.length} accounts</div>{/if}
        {#each r.hosts as h (h.id)}
          {@const i = identityOf(h.id)}
          <label class="flex cursor-pointer items-center gap-2 rounded-md border px-3 py-1.5 text-sm {selected.includes(h.id) ? 'border-accent/60 bg-accent/10' : 'border-line'} {r.title ? 'ml-4' : ''}">
            <input type="checkbox" class="accent-input" checked={selected.includes(h.id)} onchange={() => toggle(h.id)} />
            <span class="min-w-0 flex-1 truncate">{h.data!.label} <span class="text-xs text-fg-muted">· {h.data!.hostname}{h.data!.port !== 22 ? `:${h.data!.port}` : ""}</span></span>
            <span class="shrink-0 text-xs text-fg-muted">{i ? `${accountName(h.data!, i)} · ${AUTH_LABEL[authKind(i)]}` : AUTH_LABEL.ask}</span>
          </label>
        {/each}
      {/each}
      {#if rows.length === 0}<p class="py-6 text-center text-xs text-fg-muted">No SSH hosts match.</p>{/if}
    </div>
  {:else if step === "detect"}
    <p class="mb-2 text-xs text-fg-muted">Looking at each host, read-only: its system, which programs and files are there, and what this account may read. Nothing is changed and no file is opened.</p>
    <ul class="space-y-2">
      {#each selected as id (id)}
        {@const env = fim.data.envs[id]}
        <li class="rounded-lg border border-line p-3 text-sm">
          <div class="flex items-center gap-2"><span class="min-w-0 flex-1 truncate font-medium">{name(id)}</span>
            {#if fim.probing.has(id)}<Loader2 size={14} class="animate-spin text-fg-muted" aria-label="Checking" />{:else if errors[id]}<Badge tone="danger">Could not check</Badge>{:else if env}<Badge tone="success">Checked</Badge>{/if}</div>
          {#if errors[id]}<p class="mt-1 text-xs text-danger" role="alert">{errors[id]}</p>
          {:else if env}
            <p class="mt-1 text-xs text-fg-muted">{env.os.pretty || env.kernel || "Unknown system"} · {DETECT_LABEL[env.os.status]} · init: {env.init || "unknown"} · scans as {env.user || "an unknown user"}{env.uid === 0 ? " (root)" : ""} · SHA-256 {env.hashTool ? `via ${env.hashTool}` : "not available"}</p>
            {#if env.uid !== null && env.uid !== 0}<p class="mt-1 flex items-start gap-1.5 text-xs text-warning"><AlertTriangle size={12} class="mt-0.5 shrink-0" />This account is not root, so some protected files (such as /etc/shadow) may not be readable. SSHVault does not escalate; you can pick another connection of this server that has access.</p>{/if}
            {#if !env.hashTool}<p class="mt-1 text-xs text-warning">No SHA-256 tool, so content changes cannot be detected on this host; only metadata.</p>{/if}
          {/if}
        </li>
      {/each}
    </ul>
  {:else if step === "profile"}
    <fieldset class="mb-3 grid gap-2 sm:grid-cols-3">
      <legend class="sr-only">Protection level</legend>
      {#each PROFILES as p (p.id)}
        <label class="cursor-pointer rounded-lg border p-3 text-sm {profile === p.id ? 'border-accent bg-accent/10' : 'border-line'}">
          <input class="sr-only" type="radio" name="profile" value={p.id} bind:group={profile} onchange={() => (overrides = {})} />
          <span class="flex items-center gap-1.5 font-medium">{p.name}{#if p.id === "recommended"}<Badge tone="accent">Suggested</Badge>{/if}</span>
          <span class="mt-1 block text-xs text-fg-muted">{p.description}</span>
        </label>
      {/each}
    </fieldset>
    {#each probed as id (id)}
      <h4 class="mb-1 mt-2 text-xs font-semibold text-fg-muted">{name(id)}</h4>
      <ul class="space-y-1.5">
        {#each recs(id) as r (r.templateId)}
          {@const open = expanded[`${id}:${r.templateId}`]}
          <li class="rounded-lg border border-line {r.status === 'not_applicable' ? 'opacity-60' : ''}">
            <div class="flex items-center gap-2 px-3 py-2">
              <input type="checkbox" class="accent-input" aria-label="Protect {r.name}" checked={r.included && actionable(r)} disabled={!actionable(r) || profile === "essential" && !r.included && false} onchange={(e) => (overrides = { ...overrides, [id]: { ...overrides[id], [r.category]: e.currentTarget.checked } })} />
              <button class="flex min-w-0 flex-1 items-center gap-1.5 text-left text-sm" aria-expanded={!!open} onclick={() => (expanded[`${id}:${r.templateId}`] = !open)}>{#if open}<ChevronDown size={13} />{:else}<ChevronRight size={13} />{/if}<span class="truncate font-medium">{r.name}</span></button>
              <Badge tone={SEV_TONE[r.severity]}>{SEV_LABEL[r.severity]}</Badge>
              <Badge tone={REC_TONE[r.status]}>{REC_LABEL[r.status]}</Badge>
            </div>
            {#if open}
              <div class="border-t border-line px-3 py-2 text-xs">
                <p class="text-fg-muted">{r.why}</p>
                <p class="mt-1 text-fg-muted">Evidence: {DETECT_LABEL[r.evidence]}. Checked every {Math.round(r.intervalSecs / 60)} min.</p>
                <ul class="mt-1.5 space-y-0.5">
                  {#each r.paths as p (p.path)}
                    <li class="flex items-center gap-2"><span class="min-w-0 flex-1 truncate font-mono" title={p.path}>{p.path}</span><span class={p.state === "found" ? "text-success" : p.state === "unreadable" ? "text-warning" : "text-fg-muted"}>{p.state === "found" ? "found" : p.state === "unreadable" ? "needs permission" : "not on this host"}</span></li>
                  {/each}
                  {#if r.paths.length === 0}<li class="text-fg-muted">{r.status === "not_applicable" ? "Nothing to watch here." : "No places were found."}</li>{/if}
                </ul>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/each}
    {#if probed.length === 0}<p class="text-xs text-warning">None of the selected hosts could be checked, so there is nothing to recommend. Go back and retry.</p>{/if}
  {:else if step === "review"}
    <div class="grid grid-cols-2 gap-2 sm:grid-cols-5" role="group" aria-label="Protection summary">
      {#each [["Hosts", selected.length], ["Categories", totals.categories], ["Detected paths", totals.detected], ["Accessible", totals.accessible], ["Need permission", totals.needPermission]] as [label, v] (label)}
        <div class="rounded-lg border border-line px-3 py-2"><div class="text-[11px] text-fg-muted">{label}</div><div class="text-lg font-semibold tabular-nums">{v}</div></div>
      {/each}
    </div>
    {#each selected as id (id)}
      <h4 class="mb-1 mt-3 text-xs font-semibold text-fg-muted">{name(id)}</h4>
      <ul class="space-y-0.5 text-sm">{#each chosen(id) as r (r.templateId)}<li class="flex items-center gap-2"><Check size={13} class="text-success" />{r.name}<span class="text-xs text-fg-muted">· {r.paths.filter((p) => p.state !== "missing").length} path{r.paths.filter((p) => p.state !== "missing").length === 1 ? "" : "s"}</span></li>{/each}
        {#if chosen(id).length === 0}<li class="text-xs text-fg-muted">Nothing selected.</li>{/if}</ul>
    {/each}
    <p class="mt-3 text-xs text-fg-muted">Next, SSHVault reads these files once (digests and details only, never the content) to make a baseline for you to review. Nothing is watched until you approve it.</p>
  {:else}
    <p class="mb-2 text-xs text-fg-muted">A baseline is what you accept as normal. Approve it only if these files are as they should be. Reading a file does not prove it is safe.</p>
    <ul class="space-y-2">
      {#each policiesMade as p (p.id)}
        {@const set = fim.data.baselines[p.id]}
        <li class="rounded-lg border border-line p-3 text-sm">
          <div class="flex items-center gap-2"><span class="min-w-0 flex-1 truncate font-medium">{name(p.hostId)} · {p.name}</span>
            {#if set?.approved}<Badge tone="success">Approved</Badge>{:else if set?.candidate}<Badge tone="accent">Review</Badge>{:else}<Badge tone="warning">No baseline</Badge>{/if}</div>
          {#if set?.candidate}
            <p class="mt-1 text-xs text-fg-muted">{Object.keys(set.candidate.entries).length} path{Object.keys(set.candidate.entries).length === 1 ? "" : "s"} read{#if Object.keys(set.candidate.gaps).length}; {Object.keys(set.candidate.gaps).length} could not be fully checked ({[...new Set(Object.values(set.candidate.gaps))][0]}){/if}.</p>
            <button class="mt-1.5 text-xs text-accent hover:underline" aria-expanded={!!expanded[p.id]} onclick={() => (expanded[p.id] = !expanded[p.id])}>{expanded[p.id] ? "Hide" : "Show"} paths</button>
            {#if expanded[p.id]}<ul class="mt-1 max-h-32 overflow-auto font-mono text-[11px]">{#each Object.values(set.candidate.entries) as e (e.path)}<li class="truncate" title={e.path}>{e.path} <span class="text-fg-muted">{e.mode ?? ""} {e.sha256 ? e.sha256.slice(0, 12) : "—"}</span></li>{/each}</ul>{/if}
            <div class="mt-2 flex gap-2"><button class="btn-primary py-1 text-xs" onclick={() => fim.approve(p.id)}><Check size={12} /> Approve baseline</button><button class="btn-ghost py-1 text-xs" onclick={() => fim.discardCandidate(p.id)}>Discard</button></div>
          {:else if !set?.approved}<p class="mt-1 text-xs text-warning">The host could not be read, so there is no baseline to review. It stays unprotected; try again from the host's page.</p>{/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#snippet footer()}
    {#if step === "hosts"}
      <button class="btn-ghost" onclick={onclose}>Cancel</button>
      <button class="btn-primary" disabled={selected.length === 0} onclick={detect}>Detect environment ({selected.length})</button>
    {:else if step === "detect"}
      <button class="btn-ghost" onclick={() => (step = "hosts")} disabled={busy}>Back</button>
      {#if Object.keys(errors).length}<button class="btn-secondary" onclick={detect} disabled={busy}>Retry</button>{/if}
      <button class="btn-primary" disabled={busy || probed.length === 0} onclick={() => (step = "profile")}>Choose protection</button>
    {:else if step === "profile"}
      <button class="btn-ghost" onclick={() => (step = "detect")}>Back</button>
      <button class="btn-primary" disabled={probed.length === 0} onclick={() => (step = "review")}>Review</button>
    {:else if step === "review"}
      <button class="btn-ghost" onclick={() => (step = "profile")} disabled={busy}>Back</button>
      <button class="btn-primary" disabled={busy || totals.categories === 0} onclick={create}>{#if busy}<Loader2 size={14} class="animate-spin" />{/if} Create baselines</button>
    {:else}
      <button class="btn-ghost" onclick={onclose}>Close</button>
      {#if pending.length > 1}<button class="btn-secondary" onclick={() => pending.forEach((p) => fim.approve(p.id))}>Approve all reviewed</button>{/if}
      <button class="btn-primary" onclick={() => onfinish(selected[0])}>Done</button>
    {/if}
  {/snippet}
</Modal>
