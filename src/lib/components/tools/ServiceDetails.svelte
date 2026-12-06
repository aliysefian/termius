<script lang="ts">
  // One service: its state, what it has done, and its settings. A service is only "Running" while the backend says it
  // is; a saved definition alone is shown as Stopped.
  import { Copy, ExternalLink, Pencil, Play, RotateCw, Square, Trash2, Waypoints, X } from "lucide-svelte";
  import { openUrl as openInBrowser } from "@tauri-apps/plugin-opener";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import Badge from "../Badge.svelte";
  import EmptyState from "../EmptyState.svelte";
  import RequestInspector from "./RequestInspector.svelte";
  import { STATE_TEXT, TYPE_TEXT, bindText, entryTone, failureText, openUrl, remainingText, stateOf, stateTone, timeText, tunnelTemplate, uptimeText } from "$lib/localservices";
  import { formatBytes } from "$lib/nettools";
  import { localServices, type ServiceRow } from "$lib/stores/localservices.svelte";
  import { ui } from "$lib/stores/ui.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";

  let { row, now, onedit, onclose }: { row: ServiceRow; now: number; onedit: () => void; onclose?: () => void } = $props();

  let tab = $state<"overview" | "activity" | "configuration">("overview");
  const st = $derived(stateOf(row.runtime));
  const busy = $derived(!!localServices.pending[row.id]);
  const url = $derived(openUrl(row.def, row.runtime));
  const failure = $derived(failureText(row.runtime));
  const tunnel = $derived(tunnelTemplate(row.def, row.runtime, vaultStore.hosts[0]?.id ?? ""));
  const isHook = $derived(row.def.type === "webhook_receiver");

  async function copy(text: string, what: string) {
    try {
      await writeText(text);
      ui.notify("info", `${what} copied.`);
    } catch {
      ui.notify("error", `Could not copy the ${what.toLowerCase()}.`);
    }
  }

  async function browse() {
    if (!url) return;
    try {
      await openInBrowser(url);
    } catch (e) {
      ui.notify("error", `Could not open the browser: ${e instanceof Error ? e.message : String(e)}`);
    }
  }

  const TABS = $derived([
    ["overview", "Overview"],
    ["activity", isHook ? "Requests" : "Downloads"],
    ["configuration", "Configuration"],
  ] as const);
</script>

<div class="flex min-h-0 flex-1 flex-col">
  <div class="flex items-start justify-between gap-2 border-b border-line p-4">
    <div class="min-w-0">
      <h2 class="truncate text-[16px] font-semibold leading-6">{row.def.name}</h2>
      <p class="mt-0.5 flex flex-wrap items-center gap-2 text-xs text-fg-muted">{TYPE_TEXT[row.def.type]} <Badge tone={stateTone(st)}>{STATE_TEXT[st]}</Badge></p>
    </div>
    {#if onclose}<button class="icon-btn h-8 w-8" title="Close details" aria-label="Close details" onclick={onclose}><X size={15} /></button>{/if}
  </div>

  <div class="flex gap-1 border-b border-line px-3" role="tablist" aria-label="Service sections">
    {#each TABS as [id, label] (id)}
      <button role="tab" aria-selected={tab === id} class="-mb-px border-b-2 px-3 py-2 text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent {tab === id ? 'border-accent font-medium' : 'border-transparent text-fg-muted hover:text-fg'}" onclick={() => (tab = id)}>{label}</button>
    {/each}
  </div>

  {#if tab === "overview"}
    <div class="flex-1 space-y-4 overflow-auto p-4 text-sm">
      {#if failure}<p class="rounded-lg border border-danger/40 bg-danger/10 px-3 py-2 text-danger" role="alert">{failure}</p>{/if}
      {#if row.runtime?.note && st === "stopped"}<p class="rounded-lg border border-line px-3 py-2 text-fg-muted">{row.runtime.note}</p>{/if}
      <dl class="grid grid-cols-[7rem_1fr] gap-x-3 gap-y-1.5 text-xs">
        <dt class="text-fg-muted">Address</dt>
        <dd class="flex flex-wrap items-center gap-1 font-mono">
          {bindText(row.def, row.runtime)}
          {#if url}<button class="icon-btn h-6 w-6" title="Copy address" aria-label="Copy address" onclick={() => void copy(url, "Address")}><Copy size={12} /></button>{/if}
        </dd>
        {#if isHook && row.def.type === "webhook_receiver"}<dt class="text-fg-muted">Endpoint</dt><dd class="font-mono">{row.def.path}</dd>{/if}
        {#if row.def.type === "http_file_server"}<dt class="text-fg-muted">Folder</dt><dd class="break-all font-mono">{row.def.directory}</dd>{/if}
        {#if st === "running"}
          <dt class="text-fg-muted">Uptime</dt><dd>{uptimeText(row.runtime?.started_ms ?? null, now)}</dd>
          {#if row.runtime?.expires_ms}<dt class="text-fg-muted">Stops in</dt><dd>{remainingText(row.runtime.expires_ms, now)}</dd>{/if}
        {/if}
        <dt class="text-fg-muted">{isHook ? "Requests" : "Downloads"}</dt><dd>{row.runtime?.requests ?? 0}{row.runtime?.bytes ? ` · ${formatBytes(row.runtime.bytes)}` : ""}</dd>
        <dt class="text-fg-muted">Reachable from</dt><dd>This computer only</dd>
      </dl>

      <div class="flex flex-wrap gap-2">
        {#if st === "running"}
          <button class="btn-secondary" disabled={busy} onclick={() => void localServices.stop(row.id)}><Square size={14} /> Stop</button>
          <button class="btn-secondary" disabled={busy} onclick={() => void localServices.restart(row.id)}><RotateCw size={14} /> Restart</button>
          {#if !isHook}<button class="btn-secondary" onclick={() => void browse()}><ExternalLink size={14} /> Open</button>{/if}
        {:else}
          <button class="btn-primary" disabled={busy || st === "starting"} onclick={() => void localServices.start(row.id)}><Play size={14} /> Start</button>
        {/if}
      </div>

      {#if st === "running" && tunnel}
        <div class="rounded-lg border border-line p-3">
          <p class="text-xs font-medium">Reach it from another computer</p>
          <p class="mt-1 text-xs text-fg-muted">Offer this service on an SSH server with a remote tunnel. Who can then reach it depends on that server's settings, and the service itself still has no login of its own. The form opens filled in; nothing is created until you save it.</p>
          <button class="btn-secondary mt-2 h-8 text-xs" onclick={() => (ui.modal = { kind: "forward", id: null, template: tunnel })}><Waypoints size={13} /> Share through an SSH tunnel…</button>
        </div>
      {/if}

      <div class="flex gap-2 border-t border-line pt-3">
        <button class="btn-ghost text-danger" onclick={() => void localServices.remove(row.id)}><Trash2 size={14} /> Delete</button>
      </div>
    </div>
  {:else if tab === "activity"}
    {#if localServices.entry && localServices.selectedSeq !== null}
      <RequestInspector entry={localServices.entry} onback={() => { localServices.entry = null; localServices.selectedSeq = null; }} />
    {:else}
      <div class="flex items-center justify-between gap-2 border-b border-line px-4 py-2 text-xs text-fg-muted">
        <span>Last {localServices.activity.length} kept, newest first. Kept in memory only.</span>
        <button class="btn-ghost h-7 px-2 text-xs" disabled={localServices.activity.length === 0} onclick={() => void localServices.clearActivity(row.id)}><Trash2 size={13} /> Clear</button>
      </div>
      <div class="min-h-0 flex-1 overflow-auto" role="log" aria-label="Recent activity">
        {#if localServices.activity.length === 0}
          <EmptyState text={isHook ? "No requests yet. Send one to the address shown on the Overview tab." : "No downloads yet."} compact />
        {:else}
          <ul>
            {#each [...localServices.activity].reverse() as e (e.seq)}
              <li class="border-b border-line">
                {#if isHook}
                  <button class="flex w-full items-center gap-2 px-4 py-2 text-left text-xs hover:bg-panel-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-accent" onclick={() => void localServices.openEntry(e.seq)}>
                    <span class="w-14 shrink-0 font-mono font-medium">{e.method}</span>
                    <span class="min-w-0 flex-1 truncate font-mono">{e.path}</span>
                    <Badge tone={entryTone(e.status)}>{e.status}</Badge>
                    <span class="w-16 shrink-0 text-right text-fg-muted">{timeText(e.at_ms)}</span>
                  </button>
                {:else}
                  <div class="flex items-center gap-2 px-4 py-2 text-xs">
                    <span class="w-10 shrink-0 font-mono font-medium">{e.method}</span>
                    <span class="min-w-0 flex-1 truncate font-mono" title={e.path}>{e.path}</span>
                    <Badge tone={entryTone(e.status)}>{e.status}</Badge>
                    <span class="w-16 shrink-0 text-right text-fg-muted">{formatBytes(e.size)}</span>
                  </div>
                {/if}
                {#if e.note}<p class="px-4 pb-2 text-[11px] text-warning">{e.note}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}
  {:else}
    <div class="flex-1 space-y-3 overflow-auto p-4 text-sm">
      <dl class="grid grid-cols-[8rem_1fr] gap-x-3 gap-y-1.5 text-xs">
        <dt class="text-fg-muted">Type</dt><dd>{TYPE_TEXT[row.def.type]}</dd>
        <dt class="text-fg-muted">Listens on</dt><dd class="font-mono">{row.def.bind_address}:{row.def.port === 0 ? "a free port" : row.def.port}</dd>
        <dt class="text-fg-muted">Stops after</dt><dd>{row.def.expire_minutes === null ? "never" : `${row.def.expire_minutes} min`}</dd>
        {#if row.def.type === "http_file_server"}
          <dt class="text-fg-muted">Folder</dt><dd class="break-all font-mono">{row.def.directory}</dd>
          <dt class="text-fg-muted">File listing</dt><dd>{row.def.listing ? "on" : "off"}</dd>
          <dt class="text-fg-muted">Hidden files</dt><dd>{row.def.allow_hidden ? "shared" : "not shared"}</dd>
        {:else}
          <dt class="text-fg-muted">Endpoint</dt><dd class="font-mono">{row.def.path}</dd>
          <dt class="text-fg-muted">Body preview</dt><dd>{row.def.capture_body ? `kept (up to ${row.def.max_body_kb} KB)` : "not kept"}</dd>
          <dt class="text-fg-muted">Reply</dt><dd class="font-mono">{row.def.response_status} {row.def.response_body}</dd>
          <dt class="text-fg-muted">History</dt><dd>{row.def.history} requests</dd>
        {/if}
      </dl>
      <button class="btn-secondary" onclick={onedit}><Pencil size={14} /> Edit…</button>
      {#if st === "running"}<p class="text-xs text-fg-muted">Changes take effect the next time the service starts.</p>{/if}
    </div>
  {/if}
</div>
