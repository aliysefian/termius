<script lang="ts">
  import { onMount } from "svelte";
  import { usage, type AuditEntry } from "$lib/intelligence";
  import { intelligence } from "$lib/stores/intelligence.svelte";
  import * as api from "$lib/api";
  import { errorMessage } from "$lib/types";

  let entries = $state<AuditEntry[]>([]);
  let error = $state("");
  const name = (id: string | null) => (id ? (intelligence.settings?.providers.find((p) => p.id === id)?.name ?? "Removed provider") : "");
  const EVENTS: Record<string, string> = { request_prepared: "Request prepared for review", request_sent: "AI request sent", request_blocked: "AI request blocked", request_failed: "AI request failed", models_listed: "Provider connection tested", connection_tested: "Provider connection tested", ai_enabled: "AI enabled", ai_disabled: "AI disabled", mcp_session_requested: "MCP client asked to connect", mcp_session_approved: "MCP session approved", mcp_session_revoked: "MCP session denied or revoked", mcp_tool_call: "MCP tool call", mcp_refused: "MCP call refused" };

  async function load() {
    try {
      entries = await api.intelligence.audit();
    } catch (e) {
      error = errorMessage(e);
    }
  }
  onMount(() => void load());
</script>

{#if error}<p class="text-sm text-danger" role="alert">{error}</p>{/if}
{#each usage(entries) as u (u.provider_id)}
  <p class="rounded-xl border border-line bg-panel p-3 text-sm">{name(u.provider_id)}: {u.requests} requests ({u.failed} failed), {u.input} input and {u.output} output tokens as reported by the provider.</p>
{/each}
<div class="flex items-center">
  <p class="text-xs text-fg-muted">Kept on this computer. No questions, answers, addresses or keys are recorded.</p>
  <button type="button" class="btn-ghost ml-auto" disabled={!entries.length} onclick={() => void api.intelligence.clearAudit().then(load)}>Clear</button>
</div>
<ul class="space-y-1 text-sm">
  {#each entries as e, i (i)}
    <li class="flex flex-wrap gap-x-3 border-b border-line py-1">
      <span class="tabular-nums text-fg-muted">{new Date(e.at_ms).toLocaleString()}</span>
      <span>{EVENTS[e.event] ?? e.event}</span>
      <span class="text-fg-muted">{name(e.provider_id)} {e.model ?? ""}{e.tool ?? ""}</span>
      {#if e.reason}<span class="text-warning">{e.reason}</span>{/if}
    </li>
  {:else}
    <li class="text-fg-muted">Nothing yet.</li>
  {/each}
</ul>
