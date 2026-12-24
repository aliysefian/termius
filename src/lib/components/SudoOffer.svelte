<script lang="ts">
  import { KeyRound, X } from "lucide-svelte";
  import { ACTIONS, actionFor, comboFor } from "$lib/shortcuts";
  import { shortUser, sudofill } from "$lib/stores/sudofill.svelte";

  // A small pill in a corner of the terminal: sudo is asking for a password and this host has one saved. It never takes
  // the terminal's focus when it appears, and `onDone` gives the focus back after either button.
  let { paneId, hostLabel, onDone }: { paneId: string; hostLabel: string; onDone: () => void } = $props();

  const offer = $derived(sudofill.offers[paneId]);
  const user = $derived(offer?.user ? shortUser(offer.user) : "");
  const action = ACTIONS.find((a) => a.id === "sudo-fill");
  const combo = $derived(action && actionFor(comboFor(action)) === action ? comboFor(action) : "");
</script>

<!-- Always there, so a screen reader hears the offer when it is put inside. -->
<div class="max-w-full" role="status">
  {#if offer}
    <div class="anim-pop pointer-events-auto flex flex-wrap items-center justify-end gap-x-3 gap-y-1.5 rounded-md border border-line bg-panel/95 px-3 py-2 text-xs shadow-sm" data-testid="sudo-offer">
      <KeyRound size={14} class="shrink-0 text-fg-muted" aria-hidden="true" />
      <span class="min-w-0 break-words">
        sudo on <span class="font-medium">{hostLabel}</span> asks for {user ? `${user}'s password` : "a password"}{#if !user}. This sends <span class="font-medium">{shortUser(offer.login)}'s</span>.{/if}
        {#if offer.repeat}<span class="block text-warning">The saved password may be wrong.</span>{/if}
      </span>
      <button
        class="btn-primary shrink-0 px-2 py-1 text-xs"
        title={combo ? `Fill password (${combo})` : undefined}
        disabled={sudofill.filling[paneId] === offer.id}
        onclick={() => {
          sudofill.fill(paneId);
          onDone();
        }}
      >
        Fill password
      </button>
      <button
        class="icon-btn h-6 w-6 shrink-0"
        title="Not now"
        aria-label="Dismiss"
        onclick={() => {
          sudofill.dismiss(paneId);
          onDone();
        }}
      >
        <X size={13} />
      </button>
    </div>
  {/if}
</div>
