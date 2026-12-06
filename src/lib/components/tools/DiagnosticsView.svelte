<script lang="ts">
  // Network Diagnostics: five small checks in one workspace. Each is a form, a Run button that becomes Cancel while it
  // works, and the last result with its time. Nothing here changes anything on the other side; a check only looks.
  import { Copy, Loader2, Play, Trash2, X } from "lucide-svelte";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import DiagnosticResult from "./DiagnosticResult.svelte";
  import { TOOLS, resultText, type ToolId } from "$lib/nettools";
  import { netDiag } from "$lib/stores/netdiag.svelte";
  import { ui } from "$lib/stores/ui.svelte";

  const tool = $derived(netDiag.tool);
  const busy = $derived(netDiag.running?.tool === tool);
  const outcome = $derived(netDiag.results[tool]);
  const info = $derived(TOOLS.find((t) => t.id === tool)!);

  function onTabKey(e: KeyboardEvent, i: number) {
    const next = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? TOOLS.length - 1 : null;
    if (next === null) return;
    e.preventDefault();
    netDiag.tool = TOOLS[(next + TOOLS.length) % TOOLS.length].id;
    netDiag.formError = null;
    queueMicrotask(() => document.getElementById(`diag-tab-${netDiag.tool}`)?.focus());
  }

  async function copy() {
    if (!outcome?.data) return;
    try {
      await writeText(resultText(tool, outcome.data));
      ui.notify("info", "Result copied.");
    } catch {
      ui.notify("error", "Could not copy the result.");
    }
  }

  const at = (ms: number) => new Date(ms).toLocaleTimeString([], { hour12: false });
  const field = "input h-9 text-sm";
</script>

<div class="flex min-h-0 min-w-0 flex-1 flex-col overflow-auto bg-base">
  <div class="mx-auto flex w-full max-w-4xl flex-col gap-5 p-6 max-md:p-4">
    <header>
      <h1 class="text-xl font-semibold tracking-tight">Network Diagnostics</h1>
      <p class="mt-0.5 text-sm text-fg-muted">Check a connection, a name, a web address or a certificate from this computer.</p>
    </header>

    <div class="flex flex-wrap gap-1 border-b border-line" role="tablist" aria-label="Diagnostic tools">
      {#each TOOLS as t, i (t.id)}
        <button
          id="diag-tab-{t.id}"
          role="tab"
          aria-selected={tool === t.id}
          aria-controls="diag-panel"
          tabindex={tool === t.id ? 0 : -1}
          class="-mb-px border-b-2 px-3 py-2 text-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent {tool === t.id ? 'border-accent font-medium text-fg' : 'border-transparent text-fg-muted hover:text-fg'}"
          onclick={() => {
            netDiag.tool = t.id;
            netDiag.formError = null;
          }}
          onkeydown={(e) => onTabKey(e, i)}>{t.label}</button>
      {/each}
    </div>

    <div id="diag-panel" role="tabpanel" aria-labelledby="diag-tab-{tool}" class="space-y-4">
      <p class="text-sm text-fg-muted">{info.hint}</p>
      <form
        class="space-y-3 rounded-xl border border-line bg-panel p-4"
        onsubmit={(e) => {
          e.preventDefault();
          void netDiag.run(tool);
        }}>
        {#if tool === "tcp"}
          <div class="grid grid-cols-[1fr_6rem_6rem] gap-3 max-sm:grid-cols-2">
            <div class="max-sm:col-span-2"><label class="label" for="d-host">Host</label><input id="d-host" class={field + " font-mono"} bind:value={netDiag.tcp.host} placeholder="example.com" spellcheck="false" autocomplete="off" /></div>
            <div><label class="label" for="d-port">Port</label><input id="d-port" class={field + " font-mono tabular-nums"} type="number" min="1" max="65535" bind:value={netDiag.tcp.port} /></div>
            <div><label class="label" for="d-to">Timeout (s)</label><input id="d-to" class={field + " tabular-nums"} type="number" min="1" max="30" bind:value={netDiag.tcp.timeout} /></div>
          </div>
        {:else if tool === "dns"}
          <div class="grid grid-cols-[1fr_8rem_6rem] gap-3 max-sm:grid-cols-2">
            <div class="max-sm:col-span-2"><label class="label" for="d-name">Name</label><input id="d-name" class={field + " font-mono"} bind:value={netDiag.dns.name} placeholder="example.com" spellcheck="false" autocomplete="off" /></div>
            <div><label class="label" for="d-type">Record type</label><select id="d-type" class={field} bind:value={netDiag.dns.type}>{#each ["A", "AAAA", "CNAME", "MX", "TXT", "NS"] as r (r)}<option>{r}</option>{/each}</select></div>
            <div><label class="label" for="d-to">Timeout (s)</label><input id="d-to" class={field + " tabular-nums"} type="number" min="1" max="30" bind:value={netDiag.dns.timeout} /></div>
          </div>
        {:else if tool === "http"}
          <div class="grid grid-cols-[6rem_1fr_6rem] gap-3 max-sm:grid-cols-2">
            <div><label class="label" for="d-method">Method</label><select id="d-method" class={field} bind:value={netDiag.http.method}>{#each ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"] as m (m)}<option>{m}</option>{/each}</select></div>
            <div class="max-sm:col-span-2 max-sm:order-last"><label class="label" for="d-url">Address</label><input id="d-url" class={field + " font-mono"} bind:value={netDiag.http.url} placeholder="https://example.com/health" spellcheck="false" autocomplete="off" /></div>
            <div><label class="label" for="d-to">Timeout (s)</label><input id="d-to" class={field + " tabular-nums"} type="number" min="1" max="30" bind:value={netDiag.http.timeout} /></div>
          </div>
          <div class="grid grid-cols-2 gap-3 max-sm:grid-cols-1">
            <div><label class="label" for="d-headers">Headers <span class="font-normal text-fg-muted">(Name: value, one per line)</span></label><textarea id="d-headers" class="input min-h-20 font-mono text-xs" bind:value={netDiag.http.headers} spellcheck="false" placeholder="Accept: application/json"></textarea></div>
            <div><label class="label" for="d-query">Query parameters <span class="font-normal text-fg-muted">(key=value)</span></label><textarea id="d-query" class="input min-h-20 font-mono text-xs" bind:value={netDiag.http.query} spellcheck="false" placeholder="page=1"></textarea></div>
          </div>
          {#if netDiag.http.method !== "GET" && netDiag.http.method !== "HEAD"}
            <div><label class="label" for="d-body">Body</label><textarea id="d-body" class="input min-h-20 font-mono text-xs" bind:value={netDiag.http.body} spellcheck="false"></textarea></div>
          {/if}
          <label class="flex items-center gap-2 text-sm"><input type="checkbox" class="accent-input" bind:checked={netDiag.http.follow} /> Follow redirects (up to 10)</label>
          <p class="text-xs text-fg-muted">The certificate is always checked; a site with an invalid one fails here rather than being skipped. Only the start of a large body is kept. Authorization, cookie and token values are hidden in what is shown.</p>
        {:else if tool === "tls"}
          <div class="grid grid-cols-[1fr_6rem_6rem] gap-3 max-sm:grid-cols-2">
            <div class="max-sm:col-span-2"><label class="label" for="d-host">Host</label><input id="d-host" class={field + " font-mono"} bind:value={netDiag.tls.host} placeholder="example.com" spellcheck="false" autocomplete="off" /></div>
            <div><label class="label" for="d-port">Port</label><input id="d-port" class={field + " font-mono tabular-nums"} type="number" min="1" max="65535" bind:value={netDiag.tls.port} /></div>
            <div><label class="label" for="d-to">Timeout (s)</label><input id="d-to" class={field + " tabular-nums"} type="number" min="1" max="30" bind:value={netDiag.tls.timeout} /></div>
          </div>
        {:else}
          <div class="grid grid-cols-[1fr_6rem] gap-3">
            <div><label class="label" for="d-addr">Local address</label><input id="d-addr" class={field + " font-mono"} bind:value={netDiag.ports.address} placeholder="127.0.0.1" spellcheck="false" autocomplete="off" /></div>
            <div><label class="label" for="d-port">Port</label><input id="d-port" class={field + " font-mono tabular-nums"} type="number" min="1" max="65535" bind:value={netDiag.ports.port} /></div>
          </div>
        {/if}

        {#if netDiag.formError}<p class="text-sm text-danger" role="alert">{netDiag.formError}</p>{/if}
        <div class="flex items-center gap-2">
          {#if busy}
            <button type="button" class="btn-secondary" onclick={() => void netDiag.cancel()}><X size={14} /> Cancel</button>
            <span class="flex items-center gap-1.5 text-sm text-fg-muted" role="status"><Loader2 size={14} class="animate-spin motion-reduce:animate-none" /> Running…</span>
          {:else}
            <button type="submit" class="btn-primary" disabled={netDiag.running !== null}><Play size={14} /> Run test</button>
          {/if}
        </div>
      </form>

      <div class="min-h-[6rem] rounded-xl border border-line bg-panel p-4" aria-live="polite" aria-label="Result">
        {#if outcome}
          <div class="mb-3 flex items-center justify-between gap-2 text-xs text-fg-muted">
            <span>Result at {at(outcome.at)}</span>
            <span class="flex gap-1">
              {#if outcome.data !== undefined}<button class="btn-ghost h-7 px-2 text-xs" onclick={() => void copy()}><Copy size={13} /> Copy</button>{/if}
              <button class="btn-ghost h-7 px-2 text-xs" onclick={() => netDiag.clear(tool)}><Trash2 size={13} /> Clear</button>
            </span>
          </div>
          {#if outcome.error}<p class="text-sm text-danger">{outcome.error}</p>{:else}<DiagnosticResult {tool} data={outcome.data} />{/if}
        {:else}
          <p class="text-sm text-fg-muted">No result yet. Fill in the form and run the test.</p>
        {/if}
      </div>
    </div>
  </div>
</div>
