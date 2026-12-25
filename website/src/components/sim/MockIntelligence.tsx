import { Check, Lock } from "lucide-react";
import { cn } from "@/lib/utils";
import { demo, hl, SimBadge, SimButton, SimInput, SimLabel, type SimProps } from "./primitives";

const TABS = ["Overview", "Timeline", "AI Assistant", "Providers", "Privacy", "MCP", "Activity"];

function Box({ id, on, label }: { id: string; on?: boolean; label: string }) {
  return (
    <span {...demo(id)} className="flex items-center gap-2 text-[12px] text-sim-fg">
      <span className={cn("flex h-3.5 w-3.5 items-center justify-center rounded border", on ? "border-sim-solid bg-sim-solid text-white" : "border-sim-line")}>{on && <Check size={10} />}</span>
      {label}
    </span>
  );
}

const card = "rounded-xl border border-sim-line bg-sim-panel p-4";

export function MockIntelligence({ state }: SimProps) {
  const tab = state.selected.intelTab || "Overview";
  const f = state.flags;
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-tl-xl bg-sim-base">
      <div className="flex shrink-0 items-center gap-1 border-b border-sim-line px-5 pt-2">
        {TABS.filter((t) => t !== "AI Assistant" || f.ai).map((t) => (
          <span key={t} {...demo(`intel-tab-${t.split(" ").pop()}`)} className={cn("-mb-px border-b-2 px-3 py-2 text-[12px]", tab === t ? "border-sim-accent font-medium text-sim-fg" : "border-transparent text-sim-muted")}>
            {t}
          </span>
        ))}
        <span className="ml-auto pb-2 text-[11px] text-sim-muted">{f.ai ? "External AI allowed" : "AI off: nothing is sent anywhere"}</span>
      </div>
      <div className="mx-auto flex w-full max-w-[720px] flex-1 flex-col gap-3 overflow-hidden p-5">
        {tab === "Overview" && (
          <>
            <div className={card}>
              <div className="flex items-center">
                <span className="text-[13px] font-semibold text-sim-fg">Hosts to check</span>
                <SimButton id="intel-background" className="ml-auto" active={f.background}>{f.background ? "Background: every hour" : "Background: off"}</SimButton>
                <SimButton id="intel-check" primary className="ml-2">Check selected</SimButton>
              </div>
              <div className="mt-3 flex gap-6">
                <Box id="intel-host-web" on={f.picked} label="web-prod" />
                <Box id="intel-host-db" on={f.picked} label="db-prod" />
              </div>
            </div>
            {f.checked && (
              <>
                <SimButton id="intel-map" className="self-start">Show on the topology map</SimButton>
                <div {...demo("intel-finding")} className={cn(card, hl(state, "intel-finding"))}>
                  <p className="text-[13px] text-sim-fg">db-prod <span className="text-sim-danger">Critical</span> <span className="text-[11px] text-sim-muted">score 70/100</span></p>
                  <p className="mt-2 text-[12px] text-sim-muted"><span className="text-sim-danger">Disk filling up</span> (93, limit 90) Find what grew on the fullest filesystem before it runs out.</p>
                </div>
                <div className={card}>
                  <p className="text-[13px] text-sim-fg">web-prod <span className="text-sim-success">Healthy</span> <span className="text-[11px] text-sim-muted">score 100/100</span></p>
                </div>
              </>
            )}
          </>
        )}
        {tab === "Timeline" && (
          <>
            <div {...demo("intel-events")} className={cn(card, "space-y-1.5", hl(state, "intel-events"))}>
              {[["14:00", "db-prod", "Health changed from healthy to critical"], ["14:00", "db-prod", "New: Disk growing fast"], ["09:00", "web-prod", "Cleared: Failed services"]].map(([at, host, what]) => (
                <p key={what} className="text-[12px] text-sim-fg"><span className="text-sim-muted">{at}</span> {host}: {what}</p>
              ))}
              <p className="text-[11px] text-sim-muted">One change following another does not show it caused it.</p>
            </div>
            <SimButton id="intel-compare">Compare with a day earlier</SimButton>
            {f.compared && (
              <div {...demo("intel-comparison")} className={cn(card, "grid grid-cols-3 gap-y-1 text-[12px] text-sim-fg", hl(state, "intel-comparison"))}>
                <span /><span className="text-sim-muted">Then</span><span className="text-sim-muted">Now</span>
                <span>Fullest disk</span><span>71%</span><span className="text-sim-danger">93%</span>
                <span>Memory</span><span>48%</span><span>51%</span>
              </div>
            )}
          </>
        )}
        {tab === "MCP" && (
          <>
            <div className={cn(card, "space-y-2")}>
              <Box id="mcp-enable" on={f.mcp} label="Allow MCP clients" />
              {f.mcp && <pre {...demo("mcp-config")} className={cn("rounded-md border border-sim-line bg-sim-base p-2 font-mono text-[11px] text-sim-fg", hl(state, "mcp-config"))}>{`{ "mcpServers": { "sshvault":
    { "command": "/usr/bin/sshvault", "args": ["mcp"] } } }`}</pre>}
            </div>
            {f.asking && !f.approved && (
              <div className={cn(card, "space-y-2 border-sim-warning/60")}>
                <p className="text-[13px] font-semibold text-sim-fg">&quot;my-agent&quot; wants to connect</p>
                <Box id="mcp-health" on={f.permHealth} label="Health status and rule findings" />
                <Box id="mcp-metrics" on={f.permMetrics} label="CPU, memory, disk and load figures" />
                <Box id="mcp-host" on={f.permHost} label="Host: db-prod" />
                <div className="flex justify-end gap-2"><SimButton id="mcp-approve" primary>Approve for 1 hour</SimButton><SimButton>Deny</SimButton></div>
              </div>
            )}
            {f.approved && !f.revoked && (
              <div {...demo("mcp-session")} className={cn(card, "flex items-center", hl(state, "mcp-session"))}>
                <span className="flex-1 text-[12px] text-sim-fg">&quot;my-agent&quot;: health:read on db-prod</span>
                <SimButton id="mcp-revoke" danger>Revoke</SimButton>
              </div>
            )}
            {f.revoked && <p className="text-[12px] text-sim-muted">No sessions. The client is refused from its next call.</p>}
          </>
        )}
        {tab === "Privacy" && (
          <div className={cn(card, "space-y-3")}>
            <Box id="intel-enable-ai" on={f.ai} label="Enable AI" />
            <Box id="intel-enable-external" on={f.external} label="Enable external AI" />
            <Box id="intel-approve" on label="Approve every request" />
            <p className="flex items-center gap-1.5 pt-1 text-[11px] text-sim-muted"><Lock size={11} /> Permanently blocked: keys, passwords, host names, addresses, logs, files.</p>
          </div>
        )}
        {tab === "Providers" && (
          <div className={cn(card, "grid grid-cols-2 gap-3")}>
            <div><SimLabel>Type</SimLabel><span className="flex h-8 items-center rounded-md border border-sim-line px-2.5 text-[12px] text-sim-fg">Sub2API (self-hosted)</span></div>
            <div><SimLabel>Base URL</SimLabel><SimInput id="intel-url" state={state} mono placeholder="https://..." /></div>
            <div><SimLabel>API key</SimLabel><SimInput id="intel-key" state={state} secret mono placeholder="Not set" /></div>
            <div><SimLabel>Model ID</SimLabel><SimInput id="intel-model" state={state} mono /></div>
            <div className="col-span-2 flex justify-end"><SimButton id="intel-save" primary>Save provider</SimButton></div>
          </div>
        )}
        {tab === "AI Assistant" && (
          <>
            <div className={cn(card, "flex items-center gap-3")}>
              <span className="flex-1 text-[12px] text-sim-fg">Which risks should I investigate first?</span>
              <SimButton id="intel-review" primary>Review what would be sent</SimButton>
            </div>
            {f.preview && !f.answer && (
              <div {...demo("intel-preview")} className={cn(card, "border-sim-accent/50", hl(state, "intel-preview"))}>
                <p className="text-[12px] font-semibold text-sim-fg">Data sharing inspector</p>
                <p className="mt-1 text-[11px] text-sim-muted">https://sub2api.example.com/v1/chat/completions <SimBadge tone="warning">LEAVES THIS COMPUTER</SimBadge></p>
                <pre className="mt-2 rounded-md border border-sim-line bg-sim-base p-2 font-mono text-[11px] leading-relaxed text-sim-fg">{`{"hosts":[{"host":"host_4f2a9c1e","status":"critical"},
          {"host":"host_b07d33a8","status":"healthy"}],
 "findings":[{"host":"host_4f2a9c1e","rule":"disk_full",
              "severity":"critical"}]}`}</pre>
                <div className="mt-2 flex gap-2"><SimButton id="intel-send" primary>Approve and send</SimButton><SimButton>Discard</SimButton></div>
              </div>
            )}
            {f.answer && (
              <div {...demo("intel-answer")} className={cn(card, hl(state, "intel-answer"))}>
                <p className="text-[11px] text-sim-muted">Generated by a model, so check it before acting on it</p>
                <p className="mt-2 text-[12px] leading-relaxed text-sim-fg">Start with db-prod: its fullest disk has crossed the critical limit. A likely cause is log or data growth (hypothesis). Check what grew before writes fail. web-prod shows no findings.</p>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
