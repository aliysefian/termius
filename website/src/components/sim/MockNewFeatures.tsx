import { Activity, Bell, Box, Check, ChevronRight, CircleAlert, Container, FileCheck2, FolderTree, HeartPulse, Mail, Network, RefreshCw, Search, Server, Settings, ShieldCheck, SquareTerminal, Workflow } from "lucide-react";
import { cn } from "@/lib/utils";
import { demo, hl, SimBadge, SimButton, SimDialog, SimInput, SimLabel, StatusDot, type SimProps } from "./primitives";

function Header({ title, sub, children }: { title: string; sub: string; children?: React.ReactNode }) {
  return (
    <div className="flex h-[58px] shrink-0 items-center gap-3 border-b border-sim-line px-5">
      <div>
        <h3 className="text-[15px] font-semibold text-sim-fg">{title}</h3>
        <p className="text-[11px] text-sim-muted">{sub}</p>
      </div>
      <div className="ml-auto flex items-center gap-2">{children}</div>
    </div>
  );
}

const resources = [
  { id: "api", icon: Container, label: "api", sub: "container · healthy", tone: "success" as const },
  { id: "nginx", icon: Workflow, label: "nginx.service", sub: "systemd · active", tone: "success" as const },
  { id: "deploy", icon: SquareTerminal, label: "deploy", sub: "tmux · 2 windows", tone: "accent" as const },
];

export function MockInfrastructure({ state }: SimProps) {
  const selected = state.selected.resource || "api";
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-tl-xl bg-sim-base">
      <Header title="Infrastructure Explorer" sub="Hosts, containers, services and tmux sessions in one verified inventory.">
        <span className="flex items-center gap-1.5 text-[11px] text-sim-success"><Check size={12} /> Discovery complete</span>
        <SimButton><RefreshCw size={11} /> Refresh</SimButton>
      </Header>
      <div className="grid min-h-0 flex-1 grid-cols-[250px_minmax(0,1fr)_260px]">
        <aside className="border-r border-sim-line bg-sim-panel/45 p-3">
          <div className="mb-2 flex items-center gap-2 text-[10px] font-semibold uppercase tracking-wide text-sim-muted"><FolderTree size={12} /> Inventory</div>
          <div {...demo("infra-host-prod")} className="rounded-lg bg-sim-solid/10 px-2.5 py-2 text-[12px] text-sim-fg">
            <div className="flex items-center gap-2 font-medium"><ChevronRight size={12} className="rotate-90" /><Server size={13} /> Production API <SimBadge tone="danger">PROD</SimBadge></div>
            <div className="ml-5 mt-1.5 space-y-1">
              {resources.map((r) => (
                <div key={r.id} {...demo(`infra-resource-${r.id}`)} className={cn("flex items-center gap-2 rounded-md px-2 py-1.5", selected === r.id ? "bg-sim-solid/20 text-sim-fg" : "text-sim-muted", hl(state, `infra-resource-${r.id}`))}>
                  <r.icon size={12} /><span className="truncate">{r.label}</span><StatusDot status="connected" />
                </div>
              ))}
            </div>
          </div>
          <div className="mt-2 flex items-center gap-2 rounded-lg px-2.5 py-2 text-[12px] text-sim-muted"><ChevronRight size={12} /><Server size={13} /> Database Server</div>
          <div className="mt-1 flex items-center gap-2 rounded-lg px-2.5 py-2 text-[12px] text-sim-muted"><ChevronRight size={12} /><Server size={13} /> Staging Web</div>
        </aside>

        <section className="relative overflow-hidden border-r border-sim-line bg-sim-base p-4">
          <div className="mb-3 flex items-center justify-between"><span className="text-[11px] font-medium uppercase tracking-wide text-sim-muted">Verified relationships</span><span className="text-[10px] text-sim-muted">Read 12 sec ago</span></div>
          <div className="relative h-[350px] rounded-lg border border-sim-line/70 bg-sim-panel/20">
            <svg className="absolute inset-0 h-full w-full text-sim-line" aria-hidden="true">
              <line x1="50%" y1="27%" x2="28%" y2="67%" stroke="currentColor" strokeWidth="2" />
              <line x1="50%" y1="27%" x2="52%" y2="67%" stroke="currentColor" strokeWidth="2" />
              <line x1="50%" y1="27%" x2="76%" y2="67%" stroke="currentColor" strokeWidth="2" />
            </svg>
            <div className="absolute left-1/2 top-[20%] -translate-x-1/2 rounded-lg border border-sim-solid/50 bg-sim-panel px-4 py-2 text-center shadow-lg"><Server size={18} className="mx-auto text-sim-accent" /><div className="mt-1 text-[12px] font-medium">Production API</div><div className="font-mono text-[10px] text-sim-muted">192.0.2.10</div></div>
            {resources.map((r, i) => (
              <div key={r.id} className="absolute top-[61%] w-[118px] -translate-x-1/2 rounded-lg border border-sim-line bg-sim-panel px-3 py-2 text-center" style={{ left: `${28 + i * 24}%` }}>
                <r.icon size={15} className="mx-auto text-sim-accent" /><div className="mt-1 truncate text-[11px] font-medium">{r.label}</div><SimBadge tone={r.tone}>{r.sub.split(" · ")[0]}</SimBadge>
              </div>
            ))}
          </div>
        </section>

        <aside className="p-4">
          <div className="text-[10px] font-semibold uppercase tracking-wide text-sim-muted">Inspector</div>
          <div className="mt-3 flex items-center gap-2"><Box size={18} className="text-sim-accent" /><div><div className="text-[13px] font-semibold">{selected === "nginx" ? "nginx.service" : selected === "deploy" ? "deploy" : "api"}</div><div className="text-[10px] text-sim-muted">Production API</div></div></div>
          <div className="mt-4 space-y-2 text-[11px]">
            <div className="flex justify-between border-b border-sim-line pb-2"><span className="text-sim-muted">Status</span><span className="text-sim-success">Healthy</span></div>
            <div className="flex justify-between border-b border-sim-line pb-2"><span className="text-sim-muted">Owner</span><span>systemd</span></div>
            <div className="flex justify-between border-b border-sim-line pb-2"><span className="text-sim-muted">Port</span><span className="font-mono">443</span></div>
          </div>
          <div {...demo("infra-process-nginx")} className={cn("mt-4 rounded-lg border border-sim-line bg-sim-panel p-3", hl(state, "infra-process-nginx"))}>
            <div className="flex items-center gap-2 text-[12px] font-medium"><Activity size={13} className="text-sim-accent" /> nginx <SimBadge>PID 1842</SimBadge></div>
            <div className="mt-1 font-mono text-[10px] text-sim-muted">root /usr/sbin/nginx</div>
            <SimButton id="infra-investigate" className={cn("mt-2 w-full", hl(state, "infra-investigate"))}><Search size={11} /> Why is this running?</SimButton>
          </div>
        </aside>
      </div>
      {state.panel === "why-running" && <WhyRunning state={state} />}
    </div>
  );
}

function WhyRunning({ state }: SimProps) {
  return (
    <aside className="absolute inset-y-11 right-0 z-10 w-[390px] border-l border-sim-line bg-sim-panel p-4 shadow-2xl">
      <div className="flex items-center gap-2"><Search size={15} className="text-sim-accent" /><h4 className="text-[14px] font-semibold">Why is this running?</h4><span className="ml-auto text-sim-muted">×</span></div>
      <p className="mt-1 text-[11px] text-sim-muted">Read-only process and service ownership on Production API.</p>
      <div {...demo("why-chain")} className={cn("mt-4 space-y-2", hl(state, "why-chain"))}>
        {[
          ["systemd", "PID 1", "/sbin/init"],
          ["nginx master", "PID 1842", "/usr/sbin/nginx"],
          ["nginx worker", "PID 1846", "www-data"],
        ].map(([name, pid, sub], i) => <div key={name} className="relative rounded-lg border border-sim-line bg-sim-base px-3 py-2 text-[11px]"><div className="font-medium">{name} <SimBadge>{pid}</SimBadge></div><div className="font-mono text-[10px] text-sim-muted">{sub}</div>{i < 2 && <div className="absolute -bottom-2.5 left-5 h-2.5 border-l border-sim-line" />}</div>)}
      </div>
      <div {...demo("why-unit")} className={cn("mt-4 rounded-lg border border-sim-success/30 bg-sim-success/5 p-3", hl(state, "why-unit"))}><div className="flex items-center gap-2 text-[12px] font-medium"><Settings size={13} className="text-sim-success" /> nginx.service</div><p className="mt-1 text-[10px] text-sim-muted">Loaded, enabled and active since 08:14 UTC. The service owns the master process.</p></div>
      <div className="mt-3 rounded-lg border border-sim-line p-3 text-[11px]"><div className="flex justify-between"><span className="text-sim-muted">Listening</span><span className="font-mono">0.0.0.0:443</span></div><div className="mt-2 flex justify-between"><span className="text-sim-muted">User</span><span>root → www-data</span></div></div>
    </aside>
  );
}

const monitorRows = [
  ["Production API", "192.0.2.10", "Healthy", "24 ms", "31%", "2.4 MB/s"],
  ["Database Server", "203.0.113.30", "Warning", "41 ms", "82%", "640 KB/s"],
  ["Staging Web", "198.51.100.44", "Healthy", "29 ms", "18%", "210 KB/s"],
];

export function MockMonitoring({ state }: SimProps) {
  const tab = state.selected.monitorTab || "overview";
  const baseline = Boolean(state.flags.fimBaseline);
  const changed = Boolean(state.flags.fimChanged);
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-tl-xl bg-sim-base">
      <Header title="Monitoring" sub="Health checks, alerts and file integrity while the vault is unlocked.">
        <SimButton id="monitor-channels"><Bell size={11} /> Channels</SimButton><SimButton><RefreshCw size={11} /> Refresh</SimButton>
      </Header>
      <div className="flex gap-1 border-b border-sim-line px-5 py-2 text-[11px]">
        {[["overview", "Overview"], ["checks", "Checks"], ["alerts", "Alerts"], ["integrity", "File Integrity"]].map(([id, label]) => <span key={id} {...demo(`monitor-tab-${id}`)} className={cn("rounded-md px-3 py-1.5", tab === id ? "bg-sim-solid/20 text-sim-accent" : "text-sim-muted", hl(state, `monitor-tab-${id}`))}>{label}</span>)}
      </div>
      {tab !== "integrity" ? (
        <div className="p-5">
          <div className="grid grid-cols-4 gap-3">{[["Healthy", "2", "success"], ["Warning", "1", "warning"], ["Critical", "0", "danger"], ["Offline", "0", "neutral"]].map(([k, v, tone]) => <div key={k} className="rounded-lg border border-sim-line bg-sim-panel px-3 py-2"><div className="text-[10px] uppercase text-sim-muted">{k}</div><div className="text-[20px] font-semibold">{v}</div><SimBadge tone={tone as "success" | "warning" | "danger" | "neutral"}>hosts</SimBadge></div>)}</div>
          <div className="mt-4 overflow-hidden rounded-lg border border-sim-line"><div className="grid grid-cols-[1.4fr_1fr_.8fr_.7fr_.7fr_1fr] bg-sim-panel px-3 py-2 text-[10px] uppercase text-sim-muted"><span>Host</span><span>Address</span><span>State</span><span>Latency</span><span>CPU</span><span>Download</span></div>{monitorRows.map((r) => <div key={r[0]} className="grid grid-cols-[1.4fr_1fr_.8fr_.7fr_.7fr_1fr] border-t border-sim-line px-3 py-2.5 text-[11px]"><span className="font-medium">{r[0]}</span><span className="font-mono text-sim-muted">{r[1]}</span><span className={r[2] === "Warning" ? "text-sim-warning" : "text-sim-success"}>{r[2]}</span><span>{r[3]}</span><span>{r[4]}</span><span>{r[5]}</span></div>)}</div>
        </div>
      ) : (
        <div className="min-h-0 flex-1 p-5">
          <div className="flex items-start gap-3"><span className="flex size-9 items-center justify-center rounded-lg bg-sim-accent/15 text-sim-accent"><FileCheck2 size={18} /></span><div><h4 className="text-[13px] font-semibold">File Integrity</h4><p className="text-[11px] text-sim-muted">Fingerprints and permissions only. File contents are never stored.</p></div><SimButton id="fim-setup" primary className="ml-auto"><ShieldCheck size={11} /> Set up host</SimButton></div>
          {!baseline ? <div className="mt-8 flex flex-col items-center justify-center rounded-lg border border-dashed border-sim-line py-14 text-center"><ShieldCheck size={28} className="text-sim-muted" /><div className="mt-2 text-[12px] font-medium">No approved baseline yet</div><p className="mt-1 max-w-[360px] text-[11px] text-sim-muted">Choose important configuration files and approve their current fingerprints.</p></div> : (
            <div className="mt-5 grid grid-cols-[220px_1fr] gap-4"><div className="rounded-lg border border-sim-line bg-sim-panel p-3"><div className="text-[10px] uppercase text-sim-muted">Protected host</div><div className="mt-2 flex items-center gap-2 text-[12px] font-medium"><Server size={13} /> Production API</div><div className="mt-3 text-[10px] text-sim-muted">14 files · Last scan 14:32</div><div className="mt-2 h-1.5 rounded bg-sim-base"><div className={cn("h-full rounded", changed ? "w-4/5 bg-sim-warning" : "w-full bg-sim-success")} /></div></div><div className="overflow-hidden rounded-lg border border-sim-line"><div className="grid grid-cols-[1.5fr_.8fr_1fr] bg-sim-panel px-3 py-2 text-[10px] uppercase text-sim-muted"><span>Path</span><span>Status</span><span>Last matched</span></div>{[["/etc/ssh/sshd_config", changed ? "Changed" : "Matches", changed ? "Today 14:21" : "Now"], ["/etc/passwd", "Matches", "Now"], ["/etc/systemd/system/app.service", "Matches", "Now"]].map((r) => <div key={r[0]} {...(r[1] === "Changed" ? demo("fim-change-row") : {})} className={cn("grid grid-cols-[1.5fr_.8fr_1fr] border-t border-sim-line px-3 py-3 text-[11px]", r[1] === "Changed" && "bg-sim-warning/5", hl(state, "fim-change-row"))}><span className="font-mono">{r[0]}</span><span className={r[1] === "Changed" ? "text-sim-warning" : "text-sim-success"}>{r[1]}</span><span className="text-sim-muted">{r[2]}</span></div>)}</div></div>
          )}
        </div>
      )}
    </div>
  );
}

export function FimSetupDialog({ state }: SimProps) {
  const template = state.selected.fimTemplate || "ssh";
  const scanning = (state.progress.fimScan ?? 0) > 0;
  return <SimDialog title="Set up File Integrity" width={570} footer={<><SimButton>Cancel</SimButton><SimButton id="fim-approve" primary><ShieldCheck size={11} /> Approve baseline</SimButton></>}>
    <div><SimLabel>Host</SimLabel><div className="rounded-md border border-sim-line bg-sim-base px-3 py-2 text-[12px]">Production API <span className="ml-2 font-mono text-[10px] text-sim-muted">demo@192.0.2.10</span></div></div>
    <div><SimLabel>Templates</SimLabel><div className="grid grid-cols-3 gap-2">{[["accounts", "Accounts"], ["ssh", "SSH"], ["services", "Services"], ["tasks", "Scheduled tasks"], ["web", "Web server"], ["containers", "Containers"]].map(([id, label]) => <span key={id} {...demo(`fim-template-${id}`)} className={cn("rounded-md border px-2 py-2 text-center text-[11px]", template === id ? "border-sim-solid bg-sim-solid/15 text-sim-fg" : "border-sim-line text-sim-muted")}>{label}</span>)}</div></div>
    <div className="rounded-lg border border-sim-line bg-sim-base p-3 font-mono text-[10px] text-sim-muted"><div>/etc/ssh/sshd_config</div><div>/etc/ssh/sshd_config.d/*</div><div>/etc/hosts.allow</div><div>/etc/hosts.deny</div></div>
    {scanning && <div className="space-y-1"><div className="flex justify-between text-[10px] text-sim-muted"><span>Reading fingerprints and permissions</span><span>{state.progress.fimScan}%</span></div><div className="h-1.5 overflow-hidden rounded bg-sim-base"><div className="h-full bg-sim-solid" style={{ width: `${state.progress.fimScan}%` }} /></div></div>}
  </SimDialog>;
}

export function ChannelsDialog({ state }: SimProps) {
  return <SimDialog title="Notification channels" width={520} footer={<><SimButton>Cancel</SimButton><SimButton id="channels-save" primary>Save channels</SimButton></>}>
    <p className="text-[11px] text-sim-muted">Monitoring sends state changes only through channels you switch on.</p>
    {[["telegram", "Telegram", Bell, "Bot token and chat ID"], ["bale", "Bale", HeartPulse, "Bot token and chat ID"], ["email", "Email", Mail, "SMTP with TLS or STARTTLS"]].map(([id, label, Icon, sub]) => {
      const on = Boolean(state.flags[`channel-${id}`]);
      const C = Icon as typeof Bell;
      return <div key={id as string} {...demo(`channel-${id}`)} className="flex items-center gap-3 rounded-lg border border-sim-line bg-sim-base px-3 py-2.5"><C size={14} className="text-sim-accent" /><div className="flex-1"><div className="text-[12px] font-medium">{label as string}</div><div className="text-[10px] text-sim-muted">{sub as string}</div></div><span className={cn("rounded px-2 py-1 text-[10px]", on ? "bg-sim-success/15 text-sim-success" : "bg-sim-muted/15 text-sim-muted")}>{on ? "On" : "Off"}</span></div>;
    })}
    <div><SimLabel>Alert preview</SimLabel><div className="rounded-lg border border-sim-warning/30 bg-sim-warning/5 p-3 text-[11px]"><div className="flex items-center gap-2 font-medium text-sim-warning"><CircleAlert size={13} /> File changed on Production API</div><div className="mt-1 font-mono text-[10px] text-sim-muted">/etc/ssh/sshd_config no longer matches its baseline</div></div></div>
  </SimDialog>;
}

export function ServerGroupDialog({ state }: SimProps) {
  return <SimDialog title="Group connections as server" width={500} footer={<><SimButton>Cancel</SimButton><SimButton id="server-group-save" primary>Group connections</SimButton></>}>
    <p className="text-[11px] text-sim-muted">The connections keep their own credentials, ports, jump hosts and proxies.</p>
    <div><SimLabel>Server name</SimLabel><SimInput id="server-name" state={state} placeholder="Production API Server" /></div>
    <div><SimLabel>Default connection</SimLabel><div className="space-y-1.5">{[["prod-api", "demo@192.0.2.10:22"], ["prod-admin", "admin@192.0.2.10:2222"]].map(([id, label]) => <div key={id} {...demo(`server-default-${id}`)} className={cn("flex items-center gap-2 rounded-md border px-3 py-2 text-[11px]", state.selected.serverDefault === id ? "border-sim-solid bg-sim-solid/10" : "border-sim-line")}><span className={cn("size-3 rounded-full border", state.selected.serverDefault === id && "border-[3px] border-sim-solid")} /><span className="font-mono">{label}</span>{id === "prod-api" && <SimBadge tone="accent">deploy</SimBadge>}</div>)}</div></div>
  </SimDialog>;
}

export function MockServerGrouping({ state }: SimProps) {
  const grouped = Boolean(state.flags.serverGrouped);
  return <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-tl-xl bg-sim-base"><Header title="Hosts" sub="Saved connections, groups and servers.">{!grouped && <SimButton id="server-group-action" primary><Network size={11} /> Group as server…</SimButton>}</Header><div className="grid min-h-0 flex-1 grid-cols-[330px_1fr]">
    <div className="border-r border-sim-line p-4"><div className="mb-3 text-[10px] font-semibold uppercase tracking-wide text-sim-muted">Production</div>{grouped ? <div {...demo("server-row-production")} className={cn("rounded-lg border border-sim-solid/40 bg-sim-solid/10 p-3", hl(state, "server-row-production"))}><div className="flex items-center gap-2 text-[12px] font-semibold"><Server size={14} className="text-sim-accent" />{state.fields["server-name"] || "Production API Server"}<SimBadge tone="danger">PROD</SimBadge></div><div className="ml-5 mt-2 space-y-1.5">{[["demo", "22", "Default"], ["admin", "2222", "Admin"]].map(([user, port, badge]) => <div key={user} className="flex items-center gap-2 rounded-md bg-sim-base px-2 py-1.5 text-[11px]"><StatusDot status="connected" /><span className="font-mono">{user}@192.0.2.10:{port}</span><SimBadge tone={badge === "Default" ? "success" : "neutral"}>{badge}</SimBadge></div>)}</div></div> : <>{[["prod-api", "Production API", "demo@192.0.2.10:22"], ["prod-admin", "Production API Admin", "admin@192.0.2.10:2222"]].map(([id, name, address]) => <div key={id} {...demo(`server-select-${id}`)} className={cn("mb-2 flex items-center gap-2 rounded-lg border px-3 py-2.5", state.flags[`server-pick-${id}`] ? "border-sim-solid bg-sim-solid/10" : "border-sim-line bg-sim-panel", hl(state, `server-select-${id}`))}><span className={cn("flex size-4 items-center justify-center rounded border", state.flags[`server-pick-${id}`] ? "border-sim-solid bg-sim-solid text-white" : "border-sim-line")}>{state.flags[`server-pick-${id}`] && <Check size={10} />}</span><Server size={14} className="text-sim-muted" /><div><div className="text-[12px] font-medium">{name}</div><div className="font-mono text-[10px] text-sim-muted">{address}</div></div></div>)}</>}</div>
    <div className="p-5">{grouped ? <><div className="flex items-center gap-3"><span className="flex size-11 items-center justify-center rounded-lg bg-sim-accent/15"><Server size={22} className="text-sim-accent" /></span><div><h4 className="text-[16px] font-semibold">{state.fields["server-name"]}</h4><p className="text-[11px] text-sim-muted">2 connections · default: deploy</p></div><SimButton className="ml-auto">Manage connections</SimButton><SimButton primary>Connect</SimButton></div><div className="mt-5 grid grid-cols-2 gap-3"><div className="rounded-lg border border-sim-line p-3"><div className="text-[10px] uppercase text-sim-muted">Deploy account</div><div className="mt-1 font-mono text-[12px]">demo@192.0.2.10:22</div><div className="mt-2 text-[10px] text-sim-muted">SSH key · direct route</div></div><div className="rounded-lg border border-sim-line p-3"><div className="text-[10px] uppercase text-sim-muted">Admin account</div><div className="mt-1 font-mono text-[12px]">admin@192.0.2.10:2222</div><div className="mt-2 text-[10px] text-sim-muted">Shared credential · through Bastion</div></div></div></> : <div className="flex h-full flex-col items-center justify-center text-center"><Server size={30} className="text-sim-muted" /><p className="mt-2 text-[13px] font-medium">Select both connections</p><p className="mt-1 max-w-[300px] text-[11px] text-sim-muted">Group accounts that reach the same machine without merging their login settings.</p></div>}</div>
  </div></div>;
}
