<script lang="ts">
  // One result of a network check, in words. Credentials were hidden by the backend before they got here.
  import { CircleAlert, CircleCheck, ShieldAlert, ShieldCheck } from "lucide-svelte";
  import Badge from "../Badge.svelte";
  import { PORT_TEXT, certExpiryText, certTone, dnsSummary, formatBytes, statusTone, tcpSummary, tlsVerdict, type ToolId } from "$lib/nettools";
  import type { DnsResult, HttpOut, PortOut, TcpResult, TlsOut } from "$lib/types";

  let { tool, data }: { tool: ToolId; data: unknown } = $props();

  const tcp = $derived(data as TcpResult);
  const dns = $derived(data as DnsResult);
  const http = $derived(data as HttpOut);
  const tls = $derived(data as TlsOut);
  const port = $derived(data as PortOut);
  const verdict = $derived(tool === "tls" ? tlsVerdict(tls) : null);
</script>

{#if tool === "tcp"}
  <div class="space-y-2 text-sm">
    <div class="flex flex-wrap items-center gap-2">
      <Badge tone={tcp.connected_to ? "success" : "danger"}>{tcp.connected_to ? "Connected" : "Failed"}</Badge>
      <span class="font-mono text-xs">{tcp.host}:{tcp.port}</span>
      {#if tcp.connect_ms !== null}<span class="text-fg-muted">Connect time: {tcp.connect_ms} ms</span>{/if}
    </div>
    {#if tcp.addresses.length}<p class="text-xs text-fg-muted">Resolved: <span class="font-mono">{tcp.addresses.join(", ")}</span></p>{/if}
    <p class={tcp.connected_to ? "text-fg-muted" : "text-danger"}>{tcpSummary(tcp)}</p>
  </div>
{:else if tool === "dns"}
  <div class="space-y-2 text-sm">
    <div class="flex flex-wrap items-center gap-2">
      <Badge tone={dns.status === "ok" ? "success" : dns.status === "error" ? "danger" : "warning"}>{dns.status === "ok" ? "Answered" : dns.status === "error" ? "Error" : dns.status === "not_found" ? "Not found" : "No records"}</Badge>
      <span>{dnsSummary(dns)}</span>
      <span class="text-fg-muted">{dns.ms} ms</span>
    </div>
    {#if dns.records.length}
      <table class="w-full text-left text-xs">
        <thead class="text-fg-muted"><tr><th class="py-1 pr-3 font-medium">Name</th><th class="py-1 pr-3 font-medium">TTL</th><th class="py-1 font-medium">Data</th></tr></thead>
        <tbody class="font-mono">
          {#each dns.records as r, i (i)}<tr class="border-t border-line"><td class="py-1 pr-3 align-top">{r.name}</td><td class="py-1 pr-3 align-top tabular-nums">{r.ttl}</td><td class="break-all py-1">{r.data}</td></tr>{/each}
        </tbody>
      </table>
    {/if}
    {#if dns.error && dns.status === "error"}<p class="text-xs text-danger">{dns.error}</p>{/if}
    <p class="text-xs text-fg-muted">Resolver: {dns.resolvers.length ? dns.resolvers.join(", ") : "the system's"}</p>
  </div>
{:else if tool === "http"}
  <div class="space-y-3 text-sm">
    <div class="flex flex-wrap items-center gap-2">
      <Badge tone={statusTone(http.status)}>{http.status} {http.reason}</Badge>
      <span class="text-fg-muted">{http.duration_ms} ms · {formatBytes(http.size, http.size_capped)}{http.content_type ? ` · ${http.content_type}` : ""}</span>
    </div>
    <p class="break-all font-mono text-xs text-fg-muted">{http.final_url}{http.redirected ? " (redirected)" : ""}</p>
    <details class="rounded-lg border border-line" open>
      <summary class="cursor-pointer px-3 py-1.5 text-xs font-medium">Response headers ({http.headers.length})</summary>
      <dl class="border-t border-line px-3 py-2 font-mono text-xs">{#each http.headers as [k, v], i (i)}<div class="flex gap-2 py-0.5"><dt class="shrink-0 text-fg-muted">{k}:</dt><dd class="break-all">{v}</dd></div>{/each}</dl>
    </details>
    <details class="rounded-lg border border-line">
      <summary class="cursor-pointer px-3 py-1.5 text-xs font-medium">Request headers sent ({http.request_headers.length})</summary>
      <dl class="border-t border-line px-3 py-2 font-mono text-xs">{#each http.request_headers as [k, v], i (i)}<div class="flex gap-2 py-0.5"><dt class="shrink-0 text-fg-muted">{k}:</dt><dd class="break-all">{v}</dd></div>{/each}</dl>
    </details>
    {#if http.body_preview}
      <div>
        <p class="mb-1 text-xs font-medium">Body{http.body_truncated ? " (start only)" : ""}</p>
        <pre class="max-h-96 overflow-auto rounded-lg border border-line bg-base p-3 font-mono text-xs whitespace-pre-wrap break-all">{http.body_preview}</pre>
      </div>
    {:else if !http.body_is_text && http.size > 0}
      <p class="text-xs text-fg-muted">The body is binary data and is not shown.</p>
    {/if}
  </div>
{:else if tool === "tls" && verdict}
  <div class="space-y-3 text-sm">
    <div class="flex items-start gap-2 rounded-lg border px-3 py-2 {verdict.tone === 'success' ? 'border-success/40 bg-success/10 text-success' : 'border-danger/40 bg-danger/10 text-danger'}" role="status">
      {#if verdict.tone === "success"}<ShieldCheck size={16} class="mt-0.5 shrink-0" />{:else}<ShieldAlert size={16} class="mt-0.5 shrink-0" />{/if}
      <p>{verdict.text}</p>
    </div>
    {#if tls.protocol}<p class="text-xs text-fg-muted">Protocol: <span class="font-mono">{tls.protocol}</span>{tls.cipher ? ` · ${tls.cipher}` : ""}</p>{/if}
    {#each tls.chain as c, i (i)}
      <div class="rounded-lg border border-line p-3 text-xs">
        <div class="mb-1 flex flex-wrap items-center gap-2">
          <span class="font-medium">{i === 0 ? "Server certificate" : `Chain certificate ${i}`}</span>
          <Badge tone={certTone(c.days_left)}>{certExpiryText(c.days_left)}</Badge>
          {#if c.self_signed}<Badge tone="warning">self-signed</Badge>{/if}
        </div>
        <dl class="grid grid-cols-[6rem_1fr] gap-x-3 gap-y-0.5">
          <dt class="text-fg-muted">Subject</dt><dd class="break-all font-mono">{c.subject}</dd>
          <dt class="text-fg-muted">Issuer</dt><dd class="break-all font-mono">{c.issuer}</dd>
          <dt class="text-fg-muted">Valid from</dt><dd class="font-mono">{c.not_before}</dd>
          <dt class="text-fg-muted">Expires</dt><dd class="font-mono">{c.not_after}</dd>
          {#if c.dns_names.length}<dt class="text-fg-muted">Names</dt><dd class="break-all font-mono">{c.dns_names.join(", ")}</dd>{/if}
          <dt class="text-fg-muted">SHA-256</dt><dd class="break-all font-mono">{c.fingerprint_sha256}</dd>
        </dl>
      </div>
    {/each}
  </div>
{:else if tool === "ports"}
  <div class="flex items-start gap-2 text-sm">
    {#if port.state === "available"}<CircleCheck size={16} class="mt-0.5 text-success" />{:else}<CircleAlert size={16} class="mt-0.5 text-warning" />{/if}
    <div>
      <p class="font-medium">{PORT_TEXT[port.state]} <span class="font-mono text-xs font-normal text-fg-muted">{port.address}:{port.port}</span></p>
      <p class="text-fg-muted">{port.detail}</p>
      {#if port.state === "available"}<p class="mt-1 text-xs text-fg-muted">Another program could still take it before you use it; the real listener handles that.</p>{/if}
    </div>
  </div>
{/if}
