// File Integrity's state and its schedule. The decisions (what is approved, changed, covered) are the pure functions in
// fim/engine.ts; this holds the state, saves it, runs scans over the monitoring connection, and announces what a scan
// found through the alerts SSHVault already has. Scans run only while SSHVault is open and unlocked; nothing here
// claims to watch while the app is closed, and a restart picks up whatever is overdue.
import * as api from "$lib/api";
import { fimAlert } from "$lib/fim/alerting";
import { channelAdapter } from "$lib/fim/channels";
import { approveCandidate, captureCandidate, discardCandidate, due, ingestScan, removePolicy, upsertPolicy } from "$lib/fim/engine";
import { acknowledge, resolve } from "$lib/fim/events";
import { emptyState, type FimEvent, type FimState, type HostEnvironment, type Policy } from "$lib/fim/model";
import { policyFrom, recommend, type Recommendation } from "$lib/fim/recommend";
import { probeHost, scanPolicy, type Remote } from "$lib/fim/runner";
import { alerts } from "$lib/stores/alerts.svelte";
import { ui } from "$lib/stores/ui.svelte";
import { vaultStore } from "$lib/stores/vault.svelte";
import type { ProfileId } from "$lib/fim/model";

/** How often the schedule looks for policies that are due, and how many scans run at once. */
export const CHECK_EVERY_MS = 30_000;
export const MAX_CONCURRENT = 2;

const remote: Remote = {
  open: (h) => api.monitor.open(h),
  exec: (s, script, t) => api.monitor.exec(s, script, t),
  close: (s) => api.monitor.close(s),
};

/** Saved state read back: anything that is not the shape we wrote is ignored rather than trusted. */
export function revive(raw: string | null): FimState {
  if (!raw) return emptyState();
  try {
    const o = JSON.parse(raw) as Partial<FimState>;
    if (o?.v !== 1 || !Array.isArray(o.policies) || !Array.isArray(o.events)) return emptyState();
    return { ...emptyState(), ...o, v: 1 } as FimState;
  } catch {
    return emptyState();
  }
}

class FimStore {
  data = $state<FimState>(emptyState());
  loaded = $state(false);
  /** Policies scanning right now. */
  running = $state<Set<string>>(new Set());
  /** Hosts being looked at for the setup. */
  probing = $state<Set<string>>(new Set());
  #timer: ReturnType<typeof setInterval> | null = null;
  #save: ReturnType<typeof setTimeout> | null = null;
  #seq = 0;
  #abort = new Map<string, AbortController>();

  async load() {
    try {
      this.data = revive(await api.fim.load());
    } catch {
      this.data = emptyState();
    }
    this.loaded = true;
  }

  start() {
    if (this.#timer) return;
    this.#timer = setInterval(() => void this.tick(), CHECK_EVERY_MS);
    void this.tick();
    return () => this.stop();
  }

  stop() {
    if (this.#timer) clearInterval(this.#timer);
    this.#timer = null;
    for (const c of this.#abort.values()) c.abort();
  }

  /** Run what is due, a few at a time. A locked vault runs nothing and loses nothing. */
  async tick(now = Date.now()) {
    if (!vaultStore.unlocked) {
      this.loaded = false;
      return;
    }
    if (!this.loaded) await this.load();
    const room = MAX_CONCURRENT - this.running.size;
    if (room <= 0) return;
    for (const p of due(this.data, now, this.running).slice(0, room)) void this.scan(p.id);
  }

  #persist() {
    if (this.#save) clearTimeout(this.#save);
    this.#save = setTimeout(() => {
      this.#save = null;
      api.fim.save(JSON.stringify($state.snapshot(this.data))).catch((e) => ui.notify("error", `File Integrity could not save: ${e?.message ?? e}`));
    }, 400);
  }
  #set(next: FimState) {
    this.data = next;
    this.#persist();
  }
  newId() {
    return `${Date.now().toString(36)}-${(++this.#seq).toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
  }

  // -- setup -------------------------------------------------------------------------------------------------------

  /** Look at a host (read-only) and remember what was found. */
  async probe(hostId: string): Promise<{ env: HostEnvironment } | { error: string }> {
    this.probing = new Set([...this.probing, hostId]);
    try {
      const res = await probeHost(remote, hostId, Date.now());
      if ("env" in res) this.#set({ ...this.data, envs: { ...this.data.envs, [hostId]: res.env } });
      return res;
    } finally {
      const next = new Set(this.probing);
      next.delete(hostId);
      this.probing = next;
    }
  }

  recommendations(hostId: string, profile: ProfileId, chosen?: import("$lib/fim/model").CategoryId[]): Recommendation[] {
    const env = this.data.envs[hostId];
    if (!env) return [];
    const have = (templateId: string) => {
      const ps = this.data.policies.filter((p) => p.hostId === hostId && p.templateId === templateId);
      if (ps.length === 0) return "none" as const;
      return ps.every((p) => !!this.data.baselines[p.id]?.approved && this.data.scans[p.id]?.status === "ok") ? ("protected" as const) : ("partial" as const);
    };
    return recommend(env, profile, this.data.policies, have, chosen);
  }

  /** Make policies from the chosen recommendations and take a first scan of each as a candidate for review. Nothing is approved. */
  async createPolicies(hostId: string, recs: Recommendation[]): Promise<Policy[]> {
    const serverId = vaultStore.hostById.get(hostId)?.data?.server?.id;
    const made: Policy[] = [];
    for (const rec of recs) {
      const p = policyFrom(rec, hostId, serverId, this.newId(), Date.now());
      this.#set(upsertPolicy(this.data, p));
      made.push(p);
      const res = await scanPolicy(remote, p);
      if (res.ok && res.out.ended) this.#set(captureCandidate(this.data, p.id, res.out, hostId, Date.now()));
    }
    return made;
  }

  /** The person has reviewed the candidate and accepts it. */
  approve(policyId: string) {
    this.#set(approveCandidate(this.data, policyId, Date.now()));
    // The first check against it, so the page shows what the host is now and not "not scanned yet".
    void this.scan(policyId);
  }
  discardCandidate(policyId: string) {
    this.#set(discardCandidate(this.data, policyId));
  }
  /** A fresh candidate to review, for when the person means to accept what the host looks like now. */
  async recapture(policyId: string) {
    const p = this.data.policies.find((x) => x.id === policyId);
    if (!p) return;
    const res = await scanPolicy(remote, p);
    if (res.ok && res.out.ended) this.#set(captureCandidate(this.data, p.id, res.out, p.hostId, Date.now()));
    else ui.notify("error", `Could not read ${vaultStore.hostById.get(p.hostId)?.data?.label ?? "the host"}: ${res.ok ? "the scan did not finish" : res.error}`);
  }

  // -- scanning ----------------------------------------------------------------------------------------------------

  async scan(policyId: string): Promise<void> {
    const p = this.data.policies.find((x) => x.id === policyId);
    if (!p || this.running.has(policyId)) return;
    this.running = new Set([...this.running, policyId]);
    const ctl = new AbortController();
    this.#abort.set(policyId, ctl);
    try {
      const result = await scanPolicy(remote, p, ctl.signal);
      const now = Date.now();
      const res = ingestScan(this.data, p, result, now, () => this.newId());
      this.#set(res.state);
      const host = vaultStore.hostById.get(p.hostId)?.data?.label ?? "A host";
      alerts.announce(res.created.map((e) => fimAlert(e, p.category, host, now * 1000 + (++this.#seq % 1000))));
    } finally {
      this.#abort.delete(policyId);
      const next = new Set(this.running);
      next.delete(policyId);
      this.running = next;
    }
  }

  cancel(policyId: string) {
    this.#abort.get(policyId)?.abort();
  }

  // -- policies and events -----------------------------------------------------------------------------------------

  setEnabled(policyId: string, enabled: boolean) {
    const p = this.data.policies.find((x) => x.id === policyId);
    if (p) this.#set(upsertPolicy(this.data, { ...p, enabled }));
  }
  update(p: Policy) {
    this.#set(upsertPolicy(this.data, { ...p, customized: true }));
  }
  remove(policyId: string) {
    this.#set(removePolicy(this.data, policyId));
  }
  acknowledge(id: string) {
    this.#set({ ...this.data, events: acknowledge(this.data.events, id, Date.now()) });
  }
  resolve(id: string) {
    this.#set({ ...this.data, events: resolve(this.data.events, id, Date.now()) });
  }
  eventsFor(hostId?: string): FimEvent[] {
    return hostId ? this.data.events.filter((e) => e.hostId === hostId) : this.data.events;
  }
}

export const fim = new FimStore();

// File Integrity alerts also go to Telegram, Bale and email when those are switched on (Monitoring → Rules → channels).
alerts.notifier.add(channelAdapter((a) => api.monitoring.notifyAlert(a), (m) => ui.notify("error", m)));
