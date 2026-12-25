<script lang="ts">
  // External MCP clients: switch access on, copy the configuration, approve or revoke what is connected.
  import { onMount } from "svelte";
  import { MCP_PERMISSIONS, mcpConfig, type McpPermission, type McpSession, type McpStatus } from "$lib/intelligence";
  import { intelligence } from "$lib/stores/intelligence.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";
  import * as api from "$lib/api";
  import { errorMessage } from "$lib/types";

  const s = $derived(intelligence.settings!);
  const hosts = $derived(vaultStore.hosts.filter((h) => h.data && !h.deleted && (!h.data.protocol || h.data.protocol === "ssh")));
  const name = (id: string) => vaultStore.hostById.get(id)?.data?.label ?? "Removed host";
  const ready = $derived(s.ai_enabled && s.external_ai_enabled);

  let status = $state<McpStatus | null>(null);
  let error = $state("");
  // What is ticked for the client being approved. Nothing is ticked to begin with.
  let permissions = $state<McpPermission[]>([]);
  let chosen = $state<string[]>([]);
  let minutes = $state(60);

  async function run(work: () => Promise<McpStatus>) {
    try {
      status = await work();
      error = "";
    } catch (e) {
      error = errorMessage(e);
    }
  }
  const refresh = () => run(() => api.intelligence.mcpStatus());
  onMount(() => {
    void refresh();
    // A client can connect at any moment.
    const timer = setInterval(() => void refresh(), 3000);
    return () => clearInterval(timer);
  });

  async function toggle(on: boolean) {
    await intelligence.save((n) => (n.mcp_enabled = on));
    await refresh();
  }
  async function approve(session: McpSession) {
    await run(() => api.intelligence.mcpApprove(session.id, [...permissions], [...chosen], minutes));
  }
  const waiting = $derived(status?.sessions.filter((x) => !x.approved) ?? []);
  // One request at a time, and ticks made for one client are never carried to the next.
  const next = $derived(waiting[0]?.id);
  $effect(() => {
    void next;
    [permissions, chosen, minutes] = [[], [], 60];
  });
  const approved = $derived(status?.sessions.filter((x) => x.approved) ?? []);
</script>

<section class="space-y-2 rounded-xl border border-line bg-panel p-4">
  <label class="flex items-start gap-3 text-sm {ready ? '' : 'opacity-50'}">
    <input type="checkbox" class="mt-1" checked={s.mcp_enabled} disabled={!ready || status?.available === false} onchange={(e) => void toggle(e.currentTarget.checked)} />
    <span><span class="font-medium">Allow MCP clients</span>
      <span class="block text-xs text-fg-muted">An AI program on this computer can read what you approve, and nothing else: no commands, no files, no changes. It sees what was last checked; it cannot start a check.</span></span>
  </label>
  {#if !ready}<p class="text-xs text-warning">Needs "Enable AI" and "Enable external AI" under Privacy: what an MCP client reads usually goes to its own provider.</p>{/if}
  {#if status?.available === false}<p class="text-xs text-warning">Only on Linux. SSHVault cannot yet isolate the adapter process on this system, so MCP stays off.</p>{/if}
  {#if status?.error}<p class="text-xs text-danger" role="alert">{status.error}</p>{/if}
  {#if s.mcp_enabled && status?.listening}<p class="text-xs text-success" role="status">Listening while the vault is unlocked.</p>{/if}
</section>

{#if error}<p class="text-sm text-danger" role="alert">{error}</p>{/if}

{#if s.mcp_enabled && status?.available}
  <section class="space-y-2 rounded-xl border border-line bg-panel p-4">
    <h2 class="text-sm font-semibold">Client configuration</h2>
    <pre class="overflow-auto rounded-lg bg-base p-3 text-xs">{mcpConfig(status.command)}</pre>
    <p class="text-xs text-fg-muted">It contains no password or token. Every connection waits here for your approval. SSHVault controls only what it hands out: what else your AI program may do on this computer is set in that program.</p>
  </section>

  {#if waiting.length > 1}<p class="text-xs text-fg-muted">{waiting.length - 1} more waiting.</p>{/if}
  {#each waiting.slice(0, 1) as session (session.id)}
    <section class="space-y-3 rounded-xl border border-warning/50 bg-panel p-4" aria-label="Approve {session.name}">
      <h2 class="text-sm font-semibold">"{session.name}" wants to connect</h2>
      <p class="text-xs text-fg-muted">Started by the program {session.program}. The name in quotes is what the client calls itself; it is not verified.</p>
      <fieldset class="space-y-1 text-sm">
        <legend class="mb-1 text-xs font-semibold">May read</legend>
        {#each MCP_PERMISSIONS as p (p.id)}
          <label class="flex items-center gap-2"><input type="checkbox" value={p.id} bind:group={permissions} />{p.label}</label>
        {/each}
      </fieldset>
      <fieldset class="text-sm">
        <legend class="mb-1 text-xs font-semibold">About these hosts</legend>
        <button type="button" class="btn-ghost h-6 px-2 text-xs" onclick={() => (chosen = chosen.length === hosts.length ? [] : hosts.map((h) => h.id))}>{chosen.length === hosts.length && hosts.length ? "Select none" : "Select all"}</button>
        <div class="grid max-h-40 grid-cols-3 gap-1 overflow-auto max-md:grid-cols-2">
          {#each hosts as h (h.id)}<label class="flex items-center gap-2 truncate"><input type="checkbox" value={h.id} bind:group={chosen} />{h.data?.label}</label>{/each}
        </div>
      </fieldset>
      <div class="flex flex-wrap items-center gap-2 text-sm">
        <label for="mcp-for-{session.id}" class="text-fg-muted">For</label>
        <select id="mcp-for-{session.id}" class="input h-8 w-auto text-xs" bind:value={minutes}>
          <option value={15}>15 minutes</option><option value={60}>1 hour</option><option value={480}>8 hours</option><option value={1440}>24 hours</option>
        </select>
        <button type="button" class="btn-primary ml-auto" disabled={!permissions.length || !chosen.length} onclick={() => void approve(session)}>Approve</button>
        <button type="button" class="btn-ghost" onclick={() => void run(() => api.intelligence.mcpRevoke(session.id))}>Deny</button>
      </div>
    </section>
  {/each}

  <section class="rounded-xl border border-line bg-panel p-4">
    <h2 class="text-sm font-semibold">Approved sessions</h2>
    <ul class="mt-2 space-y-2 text-sm">
      {#each approved as session (session.id)}
        <li class="flex flex-wrap items-start gap-2 border-b border-line pb-2">
          <div class="min-w-0">
            <p>"{session.name}" <span class="text-xs text-fg-muted">({session.program}), until {new Date(session.expires_at_ms ?? 0).toLocaleTimeString()}</span></p>
            <p class="text-xs text-fg-muted">{session.permissions.join(", ")}</p>
            <p class="break-words text-xs text-fg-muted">{session.hosts.map(name).join(", ")}</p>
          </div>
          <button type="button" class="btn-ghost ml-auto text-danger" onclick={() => void run(() => api.intelligence.mcpRevoke(session.id))}>Revoke</button>
        </li>
      {:else}
        <li class="text-xs text-fg-muted">None.</li>
      {/each}
    </ul>
  </section>
{/if}
