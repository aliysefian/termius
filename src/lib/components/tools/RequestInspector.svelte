<script lang="ts">
  // One received request in full. Headers had credential values hidden by the receiver before they were kept, and the
  // body is only here if capture was on, as a preview with password and token fields hidden.
  import { ArrowLeft, Copy } from "lucide-svelte";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import Badge from "../Badge.svelte";
  import { entryTone, timeText } from "$lib/localservices";
  import { formatBytes } from "$lib/nettools";
  import { ui } from "$lib/stores/ui.svelte";
  import type { ServiceEntry } from "$lib/types";

  let { entry, onback }: { entry: ServiceEntry; onback: () => void } = $props();

  function asText(e: ServiceEntry): string {
    return [`${e.method} ${e.path}${e.query ? "?" + e.query : ""} -> ${e.status}`, `At ${timeText(e.at_ms)}, ${formatBytes(e.size)}, ${e.duration_ms} ms`, ...e.headers.map(([k, v]) => `${k}: ${v}`), "", e.body_preview ?? ""].join("\n");
  }

  async function copy() {
    try {
      await writeText(asText(entry));
      ui.notify("info", "Request copied.");
    } catch {
      ui.notify("error", "Could not copy the request.");
    }
  }
</script>

<div class="flex min-h-0 flex-1 flex-col gap-3 overflow-auto p-4 text-sm">
  <div class="flex items-center justify-between gap-2">
    <button class="btn-ghost h-8 px-2 text-xs" onclick={onback}><ArrowLeft size={14} /> Requests</button>
    <button class="btn-ghost h-8 px-2 text-xs" onclick={() => void copy()}><Copy size={13} /> Copy</button>
  </div>
  <h3 class="text-[16px] font-semibold leading-6">Request Details</h3>
  <dl class="grid grid-cols-[7rem_1fr] gap-x-3 gap-y-1 text-xs">
    <dt class="text-fg-muted">Method</dt><dd class="font-mono">{entry.method}</dd>
    <dt class="text-fg-muted">Path</dt><dd class="break-all font-mono">{entry.path}</dd>
    {#if entry.query}<dt class="text-fg-muted">Query</dt><dd class="break-all font-mono">{entry.query}</dd>{/if}
    <dt class="text-fg-muted">Response</dt><dd><Badge tone={entryTone(entry.status)}>{entry.status}</Badge></dd>
    <dt class="text-fg-muted">Content-Type</dt><dd class="break-all font-mono">{entry.content_type ?? "none"}</dd>
    <dt class="text-fg-muted">Received</dt><dd>{timeText(entry.at_ms)}</dd>
    <dt class="text-fg-muted">Size</dt><dd>{formatBytes(entry.size)}</dd>
    <dt class="text-fg-muted">Duration</dt><dd>{entry.duration_ms} ms</dd>
    {#if entry.note}<dt class="text-fg-muted">Note</dt><dd class="text-warning">{entry.note}</dd>{/if}
  </dl>
  <details class="rounded-lg border border-line" open>
    <summary class="cursor-pointer px-3 py-1.5 text-xs font-medium">Headers ({entry.headers.length})</summary>
    <dl class="border-t border-line px-3 py-2 font-mono text-xs">
      {#each entry.headers as [k, v], i (i)}<div class="flex gap-2 py-0.5"><dt class="shrink-0 text-fg-muted">{k}:</dt><dd class="break-all">{v}</dd></div>{/each}
      {#if entry.headers.length === 0}<p class="text-fg-muted">No headers were kept.</p>{/if}
    </dl>
  </details>
  <div>
    <p class="mb-1 text-xs font-medium">Body</p>
    {#if entry.body_preview}
      <pre class="max-h-80 overflow-auto rounded-lg border border-line bg-base p-3 font-mono text-xs whitespace-pre-wrap break-all">{entry.body_preview}</pre>
    {:else if entry.size === 0}
      <p class="text-xs text-fg-muted">The request had no body.</p>
    {:else}
      <p class="text-xs text-fg-muted">The body was not kept. Turn on "Keep a preview of each request body" in the receiver's settings to see it.</p>
    {/if}
  </div>
</div>
