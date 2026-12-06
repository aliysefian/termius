<script lang="ts">
  // Four steps: what kind of service, its settings, a plain-words review of what it will and won't do, and whether to
  // start it. Editing an existing service skips the first and last. A service is saved here but never started unless
  // the last step says so.
  import { ArrowRight, FileDown, Inbox, Loader2 } from "lucide-svelte";
  import { open as pickFolder } from "@tauri-apps/plugin-dialog";
  import Modal, { DISCARD } from "../Modal.svelte";
  import * as api from "$lib/api";
  import { EXPIRY_CHOICES, TYPE_HINT, TYPE_TEXT, emptyDef, reviewPoints, validateDef } from "$lib/localservices";
  import { localServices } from "$lib/stores/localservices.svelte";
  import { errorMessage, type LocalServiceDef, type PortOut, type ServiceType, type Uuid } from "$lib/types";
  import { PORT_TEXT } from "$lib/nettools";

  let { editId = null, onclose }: { editId?: Uuid | null; onclose: () => void } = $props();

  // Mounted fresh each time it opens, so capturing the starting values is intended.
  // svelte-ignore state_referenced_locally
  const existing = editId ? localServices.rows.find((r) => r.id === editId) : undefined;
  // svelte-ignore state_referenced_locally
  let def = $state<LocalServiceDef>(existing ? JSON.parse(JSON.stringify(existing.def)) : emptyDef("http_file_server"));
  // svelte-ignore state_referenced_locally
  let step = $state<1 | 2 | 3 | 4>(existing ? 2 : 1);
  let startNow = $state(true);
  let busy = $state(false);
  let portNote = $state<PortOut | null>(null);
  const editing = $derived(!!existing);
  // svelte-ignore state_referenced_locally
  const initial = JSON.stringify(def);
  const dirty = $derived(JSON.stringify(def) !== initial || step > (editing ? 2 : 1));
  const errors = $derived(validateDef(def));
  const invalid = $derived(Object.keys(errors).length > 0);
  const points = $derived(reviewPoints(def));
  const lastStep = $derived(editing ? 3 : 4);

  const TYPES: { id: ServiceType; icon: typeof Inbox }[] = [
    { id: "http_file_server", icon: FileDown },
    { id: "webhook_receiver", icon: Inbox },
  ];

  function choose(t: ServiceType) {
    if (def.type !== t) def = { ...emptyDef(t), bind_address: def.bind_address, port: def.port, expire_minutes: def.expire_minutes };
  }

  async function browse() {
    const dir = await pickFolder({ directory: true, multiple: false });
    if (typeof dir === "string" && def.type === "http_file_server") def.directory = dir;
  }

  async function checkPort() {
    portNote = def.port === 0 ? { address: def.bind_address, port: 0, state: "available", detail: "Port 0 picks a free port when the service starts." } : await api.netTools.port(def.bind_address, def.port).catch((e) => ({ address: def.bind_address, port: def.port, state: "invalid_address" as const, detail: errorMessage(e) }));
  }

  async function finish() {
    busy = true;
    try {
      const id = await localServices.save(editId, def);
      if (!id) return;
      if (!editing && startNow) await localServices.start(id);
      await localServices.select(id);
      onclose();
    } finally {
      busy = false;
    }
  }

  function next() {
    if (step === 2 && invalid) return;
    if (step < lastStep) step = (step + 1) as 1 | 2 | 3 | 4;
    else void finish();
  }
  function back() {
    if (step > (editing ? 2 : 1)) step = (step - 1) as 1 | 2 | 3 | 4;
  }
  const err = (k: string) => errors[k];
</script>

<Modal title={editing ? `Edit ${existing?.def.name ?? "service"}` : "Create Service"} {onclose} width="max-w-xl" confirmClose={dirty ? DISCARD : null}>
  <p class="mb-3 text-xs text-fg-muted" aria-live="polite">Step {editing ? step - 1 : step} of {editing ? 2 : 4}</p>

  {#if step === 1}
    <div class="space-y-2" role="radiogroup" aria-label="Service type">
      {#each TYPES as t (t.id)}
        <button type="button" role="radio" aria-checked={def.type === t.id} class="flex w-full items-start gap-3 rounded-xl border p-3 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent {def.type === t.id ? 'border-accent bg-accent/10' : 'border-line hover:bg-panel-hover'}" onclick={() => choose(t.id)}>
          <t.icon size={20} class="mt-0.5 shrink-0" />
          <span><span class="block text-sm font-medium">{TYPE_TEXT[t.id]}</span><span class="block text-xs text-fg-muted">{TYPE_HINT[t.id]}</span></span>
        </button>
      {/each}
    </div>
  {:else if step === 2}
    <div class="space-y-4">
      <div>
        <label class="label" for="s-name">Name</label>
        <input id="s-name" class="input" bind:value={def.name} aria-invalid={err("name") ? "true" : undefined} />
        {#if err("name")}<p class="mt-1 text-xs text-danger" role="alert">{err("name")}</p>{/if}
      </div>

      {#if def.type === "http_file_server"}
        <div>
          <label class="label" for="s-dir">Folder to share</label>
          <div class="flex gap-2">
            <input id="s-dir" class="input min-w-0 flex-1 font-mono text-sm" bind:value={def.directory} placeholder="/home/you/shared" spellcheck="false" aria-invalid={err("directory") ? "true" : undefined} />
            <button type="button" class="btn-secondary shrink-0" onclick={() => void browse()}>Choose…</button>
          </div>
          {#if err("directory")}<p class="mt-1 text-xs text-danger" role="alert">{err("directory")}</p>{/if}
          <p class="mt-1 text-xs text-fg-muted">Only files inside this folder can be downloaded. Nothing can be uploaded or changed.</p>
        </div>
        <label class="flex items-center gap-2 text-sm"><input type="checkbox" class="accent-input" bind:checked={def.listing} /> Show a page listing the files</label>
      {:else}
        <div class="grid grid-cols-2 gap-3">
          <div>
            <label class="label" for="s-path">Endpoint</label>
            <input id="s-path" class="input font-mono text-sm" bind:value={def.path} spellcheck="false" aria-invalid={err("path") ? "true" : undefined} />
            {#if err("path")}<p class="mt-1 text-xs text-danger" role="alert">{err("path")}</p>{/if}
          </div>
          <div>
            <label class="label" for="s-status">Reply status</label>
            <input id="s-status" class="input tabular-nums" type="number" min="200" max="599" bind:value={def.response_status} aria-invalid={err("response_status") ? "true" : undefined} />
            {#if err("response_status")}<p class="mt-1 text-xs text-danger" role="alert">{err("response_status")}</p>{/if}
          </div>
        </div>
        <div>
          <label class="label" for="s-body">Reply body</label>
          <textarea id="s-body" class="input min-h-16 font-mono text-xs" bind:value={def.response_body} spellcheck="false"></textarea>
          {#if err("response_body")}<p class="mt-1 text-xs text-danger" role="alert">{err("response_body")}</p>{/if}
        </div>
        <div class="rounded-lg border border-line p-3">
          <label class="flex items-start gap-2 text-sm"><input type="checkbox" class="mt-0.5 accent-input" bind:checked={def.capture_body} /> <span>Keep a preview of each request body<span class="block text-xs text-fg-muted">Off by default: bodies can hold private data. Password and token fields are hidden either way.</span></span></label>
        </div>
      {/if}

      <div class="grid grid-cols-2 gap-3">
        <div>
          <label class="label" for="s-port">Port</label>
          <div class="flex gap-2">
            <input id="s-port" class="input min-w-0 flex-1 font-mono tabular-nums" type="number" min="0" max="65535" bind:value={def.port} aria-invalid={err("port") ? "true" : undefined} />
            <button type="button" class="btn-secondary shrink-0" onclick={() => void checkPort()}>Check</button>
          </div>
          {#if err("port")}<p class="mt-1 text-xs text-danger" role="alert">{err("port")}</p>{:else if portNote}<p class="mt-1 text-xs {portNote.state === 'available' ? 'text-success' : 'text-warning'}" role="status">{PORT_TEXT[portNote.state]}: {portNote.detail}</p>{:else}<p class="mt-1 text-xs text-fg-muted">0 picks a free port each time.</p>{/if}
        </div>
        <div>
          <label class="label" for="s-exp">Stops by itself after</label>
          <select id="s-exp" class="input" bind:value={def.expire_minutes}>{#each EXPIRY_CHOICES as c (c.label)}<option value={c.minutes}>{c.label}</option>{/each}</select>
          {#if err("expire_minutes")}<p class="mt-1 text-xs text-danger" role="alert">{err("expire_minutes")}</p>{/if}
        </div>
      </div>

      <details class="rounded-lg border border-line">
        <summary class="cursor-pointer px-3 py-2 text-sm font-medium">Advanced</summary>
        <div class="space-y-3 border-t border-line p-3">
          <div>
            <label class="label" for="s-bind">Listen on</label>
            <select id="s-bind" class="input font-mono text-sm" bind:value={def.bind_address}>{#each ["127.0.0.1", "localhost", "::1"] as a (a)}<option>{a}</option>{/each}</select>
            <p class="mt-1 text-xs text-fg-muted">Only this computer's own addresses are offered. To share a service with another computer, use an SSH remote tunnel, which adds the SSH login as protection.</p>
          </div>
          {#if def.type === "http_file_server"}
            <label class="flex items-start gap-2 text-sm"><input type="checkbox" class="mt-0.5 accent-input" bind:checked={def.allow_hidden} /> <span>Share hidden files and folders<span class="block text-xs text-fg-muted">Names starting with a dot, such as .env, .git or .ssh. Leave off unless you need them.</span></span></label>
          {:else}
            <div class="grid grid-cols-2 gap-3">
              <div><label class="label" for="s-max">Largest body (KB)</label><input id="s-max" class="input tabular-nums" type="number" min="1" max="1024" bind:value={def.max_body_kb} />{#if err("max_body_kb")}<p class="mt-1 text-xs text-danger" role="alert">{err("max_body_kb")}</p>{/if}</div>
              <div><label class="label" for="s-hist">Requests to keep</label><input id="s-hist" class="input tabular-nums" type="number" min="10" max="500" bind:value={def.history} />{#if err("history")}<p class="mt-1 text-xs text-danger" role="alert">{err("history")}</p>{/if}</div>
            </div>
          {/if}
        </div>
      </details>
    </div>
  {:else if step === 3}
    <h3 class="mb-2 text-sm font-medium">Review: network exposure and security</h3>
    <ul class="space-y-2 text-sm">
      {#each points as p, i (i)}<li class="flex gap-2"><span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-accent"></span><span>{p}</span></li>{/each}
    </ul>
  {:else}
    <h3 class="mb-2 text-sm font-medium">Start</h3>
    <div class="space-y-2" role="radiogroup" aria-label="When to start">
      {#each [[true, "Create and start it now", "The address is shown as soon as it is listening."], [false, "Only create it", "Start it later from the list."]] as [v, label, hint] (label)}
        <button type="button" role="radio" aria-checked={startNow === v} class="flex w-full items-start gap-3 rounded-xl border p-3 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent {startNow === v ? 'border-accent bg-accent/10' : 'border-line hover:bg-panel-hover'}" onclick={() => (startNow = v as boolean)}>
          <span><span class="block text-sm font-medium">{label}</span><span class="block text-xs text-fg-muted">{hint}</span></span>
        </button>
      {/each}
    </div>
  {/if}

  {#snippet footer()}
    {#if step > (editing ? 2 : 1)}<button class="btn-ghost" onclick={back} disabled={busy}>Back</button>{/if}
    <div class="flex-1"></div>
    <button class="btn-ghost" onclick={onclose} disabled={busy}>Cancel</button>
    <button class="btn-primary" onclick={next} disabled={busy || (step === 2 && invalid)}>
      {#if busy}<Loader2 size={14} class="animate-spin motion-reduce:animate-none" />{/if}
      {step < lastStep ? "Next" : editing ? "Save" : startNow ? "Create and start" : "Create"}
      {#if step < lastStep}<ArrowRight size={14} />{/if}
    </button>
  {/snippet}
</Modal>
