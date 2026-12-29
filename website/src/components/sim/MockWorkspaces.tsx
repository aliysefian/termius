import type { ReactNode } from "react";
import { cn } from "@/lib/utils";
import { demo, hl, SimBadge, SimButton, SimInput, SimLabel, StatusDot, type SimProps } from "./primitives";

const card = "rounded-xl border border-sim-line bg-sim-panel p-4";

function Page({ tabs, tab, prefix, children }: { tabs: string[]; tab: string; prefix: string; children: ReactNode }) {
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-tl-xl bg-sim-base">
      <div className="flex shrink-0 items-center gap-1 border-b border-sim-line px-5 pt-2">
        {tabs.map((t) => (
          <span key={t} {...demo(`${prefix}-tab-${t.split(" ").pop()}`)} className={cn("-mb-px border-b-2 px-3 py-2 text-[12px]", tab === t ? "border-sim-accent font-medium text-sim-fg" : "border-transparent text-sim-muted")}>
            {t}
          </span>
        ))}
      </div>
      <div className="mx-auto flex w-full max-w-[760px] flex-1 flex-col gap-3 overflow-hidden p-5">{children}</div>
    </div>
  );
}

/** A result or panel that a tutorial reveals and can ring. */
function Panel({ id, state, children, className }: SimProps & { id: string; children: ReactNode; className?: string }) {
  return (
    <div {...demo(id)} className={cn(card, hl(state, id), className)}>
      {children}
    </div>
  );
}

const line = "text-[12px] text-sim-fg";
const note = "text-[11px] text-sim-muted";

export function MockNetwork({ state }: SimProps) {
  const tab = state.selected.netTab || "Network Diagnostics";
  const tool = state.selected.netTool || "TCP Check";
  const f = state.flags;
  return (
    <Page tabs={["Tunnels", "Network Diagnostics", "Local Services"]} tab={tab} prefix="net">
      {tab === "Network Diagnostics" && (
        <>
          <div className={card}>
            <div className="flex gap-1">
              {["TCP Check", "DNS", "HTTP", "TLS", "Local Port"].map((t) => (
                <SimButton key={t} id={`net-tool-${t.split(" ").pop()}`} active={tool === t}>{t}</SimButton>
              ))}
            </div>
            <div className="mt-3 flex items-end gap-2">
              <div className="flex-1"><SimLabel>Host</SimLabel><SimInput id="net-host" state={state} mono placeholder="example.com" /></div>
              <div className="w-24"><SimLabel>Port</SimLabel><SimInput id="net-port" state={state} mono /></div>
              <SimButton id="net-run" primary>Run test</SimButton>
            </div>
          </div>
          {f.tcp && tool === "TCP Check" && (
            <Panel id="net-tcp" state={state}>
              <p className={line}><SimBadge tone="success">CONNECTED</SimBadge> in 24 ms</p>
              <p className={cn(note, "mt-1")}>Something is listening. That does not show the service works.</p>
            </Panel>
          )}
          {f.tls && tool === "TLS" && (
            <Panel id="net-tls" state={state}>
              <p className={line}>example.com <SimBadge tone="success">TRUSTED BY THIS COMPUTER</SimBadge></p>
              <p className={cn(note, "mt-1")}>Issued by Example Root CA. Expires in 61 days.</p>
            </Panel>
          )}
        </>
      )}
      {tab === "Local Services" && (
        <>
          <div className="flex"><SimButton id="svc-create" primary className="ml-auto">Create Service</SimButton></div>
          {f.svcForm && !f.svcSaved && (
            <div className={cn(card, "space-y-3")}>
              <p className={line}>HTTP File Server: read-only downloads from one folder</p>
              <div><SimLabel>Folder</SimLabel><SimInput id="svc-folder" state={state} mono placeholder="Choose a folder" /></div>
              <p className={note}>Listens on this computer only (127.0.0.1). No upload, rename or delete.</p>
              <div className="flex justify-end"><SimButton id="svc-save" primary>Save</SimButton></div>
            </div>
          )}
          {f.svcSaved && (
            <Panel id="svc-row" state={state} className="flex items-center gap-3">
              <StatusDot status={f.svcRunning ? "connected" : "disconnected"} />
              <span className={cn(line, "flex-1")}>Release files <span className={note}>{f.svcRunning ? "running on 127.0.0.1:8080" : "stopped"}</span></span>
              <SimButton id="svc-start" primary={!f.svcRunning}>{f.svcRunning ? "Stop" : "Start"}</SimButton>
            </Panel>
          )}
        </>
      )}
    </Page>
  );
}

export function MockDatabases({ state }: SimProps) {
  const f = state.flags;
  return (
    <div className="flex min-h-0 flex-1 overflow-hidden rounded-tl-xl bg-sim-base">
      <div className="w-[220px] shrink-0 border-r border-sim-line p-3">
        <div className="flex items-center"><span className="text-[12px] font-semibold text-sim-fg">Databases</span><SimButton id="db-add" className="ml-auto px-2 py-0.5">+</SimButton></div>
        {f.dbSaved && <p {...demo("db-conn")} className={cn(line, "mt-3 flex items-center gap-2")}><StatusDot status={f.dbOpen ? "connected" : "disconnected"} />shop-prod</p>}
        {f.dbOpen && <p {...demo("db-table")} className={cn(note, "ml-4 mt-2")}>public / orders ≈ 12k</p>}
      </div>
      <div className="flex min-w-0 flex-1 flex-col gap-3 p-4">
        {f.dbForm && !f.dbSaved && (
          <div className={cn(card, "grid grid-cols-2 gap-3")}>
            <div><SimLabel>Name</SimLabel><SimInput id="db-name" state={state} /></div>
            <div><SimLabel>Through SSH host</SimLabel><SimInput id="db-via" state={state} placeholder="None" /></div>
            <div><SimLabel>Server (as the SSH host sees it)</SimLabel><SimInput id="db-server" state={state} mono /></div>
            <div><SimLabel>Password</SimLabel><SimInput id="db-pass" state={state} secret mono /></div>
            <div className="col-span-2 flex items-center justify-end gap-2">
              {f.dbTested && <SimBadge tone="success">CONNECTION OK</SimBadge>}
              <SimButton id="db-test">Test connection</SimButton>
              <SimButton id="db-save" primary>Save</SimButton>
            </div>
          </div>
        )}
        {f.dbOpen && (
          <div className={card}>
            <SimLabel>Query (Ctrl+Enter runs it)</SimLabel>
            <SimInput id="db-sql" state={state} mono placeholder="SELECT ..." />
            <div className="mt-2 flex justify-end"><SimButton id="db-run" primary>Run</SimButton></div>
          </div>
        )}
        {f.dbResult && (
          <Panel id="db-result" state={state}>
            <div className="grid grid-cols-3 gap-y-1 font-mono text-[11px] text-sim-fg">
              <span className={note}>id int</span><span className={note}>status text</span><span className={note}>total dec</span>
              <span>1042</span><span>paid</span><span>59.00</span>
              <span>1041</span><span>pending</span><span>18.50</span>
            </div>
            <p className={cn(note, "mt-2")}>2 rows returned</p>
          </Panel>
        )}
      </div>
    </div>
  );
}

export function MockContainers({ state }: SimProps) {
  const f = state.flags;
  const rows = [
    ["web", "nginx:1.27", "running", ""],
    ["worker", "shop/worker:4", "running", f.restarted ? "healthy" : "unhealthy"],
    ["migrate", "shop/migrate:4", "exited (0)", ""],
  ];
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden rounded-tl-xl bg-sim-base p-5">
      <div className="flex items-center gap-2">
        <span className="text-[13px] font-semibold text-sim-fg">Containers</span>
        <SimButton id="ct-source" className="ml-auto">{f.opened ? "web-prod · Docker" : "Choose a host"}</SimButton>
      </div>
      {f.picker && !f.opened && (
        <div className={card}><p {...demo("ct-host")} className={line}>web-prod</p></div>
      )}
      {f.opened && (
        <>
          <div className="grid grid-cols-4 gap-2">
            {[["Total", "3"], ["Running", "2"], ["Stopped", "1"], ["Unhealthy", f.restarted ? "0" : "1"]].map(([k, v]) => (
              <div key={k} {...demo(`ct-card-${k}`)} className={cn(card, "p-3")}><p className={note}>{k}</p><p className="text-[18px] font-semibold text-sim-fg">{v}</p></div>
            ))}
          </div>
          <div className={cn(card, "space-y-2")}>
            {rows.map(([name, image, status, health]) => (
              <div key={name} {...demo(`ct-row-${name}`)} className="flex items-center gap-3">
                <span className={cn(line, "w-20")}>{name}</span>
                <span className={cn(note, "flex-1 font-mono")}>{image}</span>
                <span className={note}>{status}</span>
                {health && <SimBadge tone={health === "healthy" ? "success" : "danger"}>{health.toUpperCase()}</SimBadge>}
                <SimButton id={`ct-logs-${name}`} className="px-2 py-0.5">Logs</SimButton>
              </div>
            ))}
          </div>
        </>
      )}
      {f.logs && (
        <Panel id="ct-logs" state={state}>
          <div className="flex items-center"><span className="text-[12px] font-semibold text-sim-fg">worker: logs</span><SimButton id="ct-restart" className="ml-auto">Restart</SimButton></div>
          <pre className="mt-2 font-mono text-[11px] text-sim-fg">{f.restarted ? "ready, waiting for jobs" : "error: queue connection lost\nerror: retrying in 30s"}</pre>
        </Panel>
      )}
    </div>
  );
}

export function MockRunbooks({ state }: SimProps) {
  const f = state.flags;
  return (
    <div className="flex min-h-0 flex-1 overflow-hidden rounded-tl-xl bg-sim-base">
      <div className="w-[190px] shrink-0 border-r border-sim-line p-3">
        <SimButton id="rb-templates" className="w-full">Templates</SimButton>
        {f.templates && <p {...demo("rb-template")} className={cn(line, "mt-3")}>Restart a service</p>}
      </div>
      <div className="flex min-w-0 flex-1 flex-col gap-3 p-4">
        {f.loaded && (
          <>
            <Panel id="rb-steps" state={state}>
              <pre className="font-mono text-[11px] leading-relaxed text-sim-fg">{`steps:
  - name: Is it running?
    run: systemctl is-active {{service|q}}
    on_error: continue
  - name: Restart
    run: sudo systemctl restart {{service|q}}`}</pre>
            </Panel>
            <div className={cn(card, "space-y-2")}>
              <div className="flex items-end gap-2">
                <div className="flex-1"><SimLabel>service</SimLabel><SimInput id="rb-param" state={state} mono placeholder="nginx" /></div>
                <span {...demo("rb-hosts")} className={cn(line, "pb-2")}>{f.hosts ? "web-prod, web-staging" : "Pick hosts"}</span>
              </div>
              <div className="flex justify-end gap-2"><SimButton id="rb-preview">Preview plan</SimButton><SimButton id="rb-run" primary>Run now</SimButton></div>
            </div>
          </>
        )}
        {f.preview && !f.confirm && !f.done && (
          <Panel id="rb-plan" state={state}>
            <p className={note}>Preview plan runs nothing</p>
            <p className="mt-1 font-mono text-[11px] text-sim-fg">sudo systemctl restart &apos;nginx&apos;</p>
          </Panel>
        )}
        {f.confirm && !f.done && (
          <Panel id="rb-confirm" state={state} className="border-sim-warning/60">
            <p className={line}>web-prod is a production host. Type the runbook&apos;s name to run.</p>
            <div className="mt-2 flex gap-2"><SimInput id="rb-typed" state={state} placeholder="Restart a service" /><SimButton id="rb-go" primary>Run</SimButton></div>
          </Panel>
        )}
        {f.done && (
          <Panel id="rb-result" state={state}>
            {["web-staging", "web-prod"].map((h) => <p key={h} className={line}>{h} <SimBadge tone="success">SUCCESS</SimBadge></p>)}
          </Panel>
        )}
      </div>
    </div>
  );
}

export function MockTopology({ state }: SimProps) {
  const chosen = state.flags.chosen;
  const node = (id: string, label: string, dot: string) => (
    <div {...demo(`topo-${id}`)} className={cn("w-[150px] rounded-lg border bg-sim-panel px-3 py-2", chosen && id === "bastion" ? "border-sim-accent" : "border-sim-line")}>
      <p className="flex items-center justify-between text-[9px] text-sim-muted">HOST <span className={cn("h-2 w-2 rounded-full", dot)} /></p>
      <p className="text-[12px] font-semibold text-sim-fg">{label}</p>
    </div>
  );
  return (
    <div className="flex min-h-0 flex-1 overflow-hidden rounded-tl-xl bg-sim-base">
      <div className="flex min-w-0 flex-1 items-center justify-center gap-3">
        {node("bastion", "bastion", "bg-sim-danger")}
        <span className="text-sim-muted">→</span>
        {node("web", "web-prod", "bg-sim-success")}
        <span className="text-sim-muted">→</span>
        {node("db", "db-prod", "bg-sim-warning")}
      </div>
      {chosen && (
        <div {...demo("topo-details")} className={cn("w-[240px] shrink-0 border-l border-sim-line bg-sim-panel p-4", hl(state, "topo-details"))}>
          <p className="text-[14px] font-semibold text-sim-fg">bastion</p>
          <p className={cn(line, "mt-3 font-semibold")}>Health: Critical</p>
          <p className={note}>Disk filling up</p>
          <p className={cn(line, "mt-3 font-semibold")}>Reached through this host (2)</p>
          <p className={note}>web-prod, db-prod</p>
        </div>
      )}
    </div>
  );
}
