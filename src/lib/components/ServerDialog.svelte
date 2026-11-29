<script lang="ts">
  import { Link2Off, Star } from "lucide-svelte";
  import Badge from "./Badge.svelte";
  import Modal from "./Modal.svelte";
  import { AUTH_LABEL, accountName, authKind } from "$lib/accounts";
  import { defaultPatches, dissolvePatches, groupPatches, renamePatches, serverGroups, ungroupPatch } from "$lib/servers";
  import { applyPatches } from "$lib/serverops";
  import { ui } from "$lib/stores/ui.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";
  import type { Uuid } from "$lib/types";

  // Group saved connections under one server, or look after a server's accounts. It only ever sets, changes or removes
  // the grouping: a connection keeps its address, port, login, jump host and proxy, and ungrouping deletes nothing.
  const modal = ui.modal as { kind: "server-group"; ids?: Uuid[]; serverId?: Uuid };
  const all = $derived(vaultStore.hosts);
  const groups = $derived(serverGroups(all));
  const existing = $derived(modal.serverId ? groups.get(modal.serverId) : undefined);
  const picked = $derived((modal.ids ?? []).map((id) => vaultStore.hostById.get(id)).filter((h): h is NonNullable<typeof h> => !!h?.data));

  // Grouping the picked hosts: a new server, or one that exists.
  let join = $state<string>("");
  const common = (() => {
    const names = (modal.ids ?? []).map((id) => vaultStore.hostById.get(id)?.data?.hostname ?? "");
    return names.length && names.every((n) => n === names[0]) ? names[0] : (vaultStore.hostById.get(modal.ids?.[0] ?? "")?.data?.label ?? "");
  })();
  // The name field starts from the server's current name (or the new server's address) and is the person's from then on.
  // svelte-ignore state_referenced_locally
  let name = $state(existing?.name ?? common);
  let busy = $state(false);
  const idOf = (h: NonNullable<(typeof all)[number]["data"]>) => {
    const id = vaultStore.effectiveIdentity(h);
    return id ? vaultStore.identityById.get(id)?.data : undefined;
  };
  const free = $derived(all.filter((h) => h.data && !h.deleted && !h.data.server && (!h.data.protocol || h.data.protocol === "ssh")));
  let adding = $state<Set<Uuid>>(new Set());

  async function groupSelected(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    const target = join ? groups.get(join) : undefined;
    const ok = await applyPatches(groupPatches(all, picked.map((h) => h.id), target?.name ?? name, target?.id), `Grouped ${picked.length} connection${picked.length === 1 ? "" : "s"} under ${target?.name ?? name.trim()}.`);
    busy = false;
    if (ok) {
      ui.selectedHosts = new Set();
      ui.modal = null;
    }
  }
  async function rename(e: SubmitEvent) {
    e.preventDefault();
    if (existing) await applyPatches(renamePatches(existing, name));
  }
  async function addMore() {
    if (!existing) return;
    if (await applyPatches(groupPatches(all, [...adding], existing.name, existing.id))) adding = new Set();
  }
</script>

{#if existing}
  <Modal title="Manage {existing.name}" onclose={() => (ui.modal = null)} width="max-w-lg">
    <div class="space-y-4 text-sm">
      <form class="flex items-end gap-2" onsubmit={rename}>
        <div class="flex-1"><label class="label" for="srv-name">Server name</label><input id="srv-name" class="input" bind:value={name} required /></div>
        <button class="btn-secondary" disabled={!name.trim() || name.trim() === existing.name}>Rename</button>
      </form>
      <section aria-labelledby="srv-accts">
        <h3 id="srv-accts" class="label">Accounts</h3>
        <ul class="divide-y divide-line rounded-md border border-line">
          {#each existing.members as m (m.id)}
            {@const i = idOf(m.data!)}
            <li class="flex items-center gap-2 px-3 py-2">
              <div class="min-w-0 flex-1">
                <div class="truncate font-medium">{accountName(m.data!, i)} {#if m.id === existing.defaultId}<Badge tone="accent">Default</Badge>{/if}</div>
                <div class="truncate text-xs text-fg-muted">{AUTH_LABEL[authKind(i)]} · {m.data!.hostname}{m.data!.port !== 22 ? `:${m.data!.port}` : ""} · {m.data!.label}</div>
              </div>
              {#if m.id === existing.defaultId}
                <button class="btn-ghost py-1 text-xs" title="Ask which account to use, instead of a default" onclick={() => applyPatches(defaultPatches(existing, null))}>Clear default</button>
              {:else}
                <button class="btn-ghost py-1 text-xs" onclick={() => applyPatches(defaultPatches(existing, m.id))}><Star size={12} /> Make default</button>
              {/if}
              <button class="btn-ghost py-1 text-xs hover:text-danger" title="Take this connection out of the server. The connection itself is kept." onclick={() => applyPatches(ungroupPatch(m))}><Link2Off size={12} /> Remove</button>
            </li>
          {/each}
        </ul>
        <p class="mt-1.5 text-xs text-fg-muted">The default is what Connect on the server uses. With none, you are asked which account. Removing a connection from the server deletes nothing.</p>
      </section>
      {#if free.length}
        <section aria-labelledby="srv-add">
          <h3 id="srv-add" class="label">Add connections</h3>
          <div class="max-h-40 space-y-1 overflow-auto rounded-md border border-line p-2">
            {#each free as h (h.id)}
              <label class="flex items-center gap-2 text-xs"><input type="checkbox" class="accent-input" checked={adding.has(h.id)} onchange={(e) => { const n = new Set(adding); if (e.currentTarget.checked) n.add(h.id); else n.delete(h.id); adding = n; }} /> {h.data!.label} <span class="text-fg-muted">· {h.data!.hostname}</span></label>
            {/each}
          </div>
          <button class="btn-secondary mt-2" disabled={!adding.size} onclick={addMore}>Add {adding.size || ""} to {existing.name}</button>
        </section>
      {/if}
    </div>
    {#snippet footer()}
      <button class="btn-ghost mr-auto hover:text-danger" onclick={async () => { if (await applyPatches(dissolvePatches(existing), `${existing.name} is ungrouped. Its connections are kept.`)) ui.modal = null; }}>Ungroup all</button>
      <button class="btn-primary" onclick={() => (ui.modal = null)}>Done</button>
    {/snippet}
  </Modal>
{:else}
  <Modal title="Group {picked.length} connection{picked.length === 1 ? '' : 's'} as a server" onclose={() => (ui.modal = null)}>
    <form id="srv-form" class="space-y-3 text-sm" onsubmit={groupSelected}>
      <p class="text-xs text-fg-muted">Shows these connections together under one server. Each keeps its own address, port, login and settings, and nothing is merged or deleted. Only connections you pick are grouped.</p>
      <ul class="rounded-md border border-line px-3 py-2 text-xs">
        {#each picked as h (h.id)}<li class="truncate">{h.data!.label} <span class="text-fg-muted">· {h.data!.hostname}{h.data!.port !== 22 ? `:${h.data!.port}` : ""}</span></li>{/each}
      </ul>
      {#if groups.size}
        <div>
          <label class="label" for="srv-join">Server</label>
          <select id="srv-join" class="input" bind:value={join}>
            <option value="">A new server</option>
            {#each [...groups.values()] as g (g.id)}<option value={g.id}>Add to {g.name}</option>{/each}
          </select>
        </div>
      {/if}
      {#if !join}
        <div><label class="label" for="srv-new">Server name</label><input id="srv-new" class="input" bind:value={name} required /></div>
      {/if}
    </form>
    {#snippet footer()}
      <button class="btn-ghost" onclick={() => (ui.modal = null)}>Cancel</button>
      <button class="btn-primary" form="srv-form" disabled={busy || picked.length === 0 || (!join && !name.trim())}>Group</button>
    {/snippet}
  </Modal>
{/if}
