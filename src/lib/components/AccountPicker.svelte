<script lang="ts">
  import { Bot, HelpCircle, KeyRound, LockKeyhole, Settings2, UserRound } from "lucide-svelte";
  import Badge from "./Badge.svelte";
  import { AUTH_LABEL, accountName, accountSummary, authKind, type AuthKind } from "$lib/accounts";
  import { ui } from "$lib/stores/ui.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";
  import type { Host, Uuid, VaultRecord } from "$lib/types";

  // Which account to connect with: every connection of the server, its login and how it authenticates, the default
  // marked. Choosing one opens exactly that saved connection; nothing is created or changed.
  let { serverId, name, members, defaultId, onclose }: { serverId: Uuid; name: string; members: VaultRecord<Host>[]; defaultId: Uuid | null; onclose: () => void } = $props();
  const ICON: Record<AuthKind, typeof KeyRound> = { password: LockKeyhole, key: KeyRound, agent: Bot, ask: HelpCircle };
  const idOf = (h: Host) => {
    const id = vaultStore.effectiveIdentity(h);
    return id ? vaultStore.identityById.get(id)?.data : undefined;
  };
  function pick(h: VaultRecord<Host>) {
    onclose();
    ui.openTerminal(h.id, h.data!.label);
  }
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape") onclose(); }} />

<button class="fixed inset-0 z-30 cursor-default" aria-label="Close" tabindex="-1" onclick={onclose}></button>
<div class="absolute left-2 right-2 top-full z-40 mt-1 rounded-lg border border-line bg-panel p-1.5 text-sm shadow-2xl" role="menu" aria-label="Connect to {name}" data-testid="account-picker">
  <div class="px-2 pb-1 pt-0.5 text-xs font-medium text-fg-muted">Connect to {name}</div>
  {#each members as m (m.id)}
    {@const i = idOf(m.data!)}
    {@const kind = authKind(i)}
    {@const Icon = ICON[kind]}
    <button class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left hover:bg-panel-hover focus-visible:bg-panel-hover" role="menuitem" title={accountSummary(m.data!, i)} onclick={() => pick(m)}>
      <UserRound size={14} class="shrink-0 text-fg-muted" aria-hidden="true" />
      <span class="min-w-0 flex-1 truncate">{accountName(m.data!, i)}</span>
      <span class="flex shrink-0 items-center gap-1 text-xs text-fg-muted"><Icon size={12} aria-hidden="true" />{AUTH_LABEL[kind]}</span>
      {#if m.id === defaultId}<Badge tone="accent">Default</Badge>{/if}
    </button>
  {/each}
  <div class="mt-1 border-t border-line pt-1">
    <button class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs text-fg-muted hover:bg-panel-hover hover:text-fg" role="menuitem" onclick={() => { onclose(); ui.modal = { kind: "server-group", serverId }; }}><Settings2 size={13} /> Manage connections…</button>
  </div>
</div>
