// Local Services state: the saved definitions (from the vault), what is running now (from the backend), and the
// recent activity of the selected service. A definition never implies a listener: a service shows as running only
// when the backend says so. It lives outside the page so that leaving and coming back finds the selection in place.

import * as api from "$lib/api";
import { ask } from "$lib/dialogs.svelte";
import { stateOf } from "$lib/localservices";
import { ui } from "$lib/stores/ui.svelte";
import { errorMessage, type LocalServiceDef, type ServiceEntry, type ServiceEntrySummary, type ServiceRuntime, type Uuid, type VaultRecord } from "$lib/types";

export type ServiceRow = { id: Uuid; rev: number; def: LocalServiceDef; runtime: ServiceRuntime | undefined };

/** How often the selected service's counters and activity are refreshed while the page is open. */
const POLL_MS = 1000;

class LocalServicesStore {
  records = $state<VaultRecord<LocalServiceDef>[]>([]);
  runtimes = $state<Record<Uuid, ServiceRuntime>>({});
  loaded = $state(false);
  selectedId = $state<Uuid | null>(null);
  activity = $state<ServiceEntrySummary[]>([]);
  entry = $state<ServiceEntry | null>(null);
  selectedSeq = $state<number | null>(null);
  /** Operations asked for and not yet answered, so a second click can't do it twice. */
  pending = $state<Record<Uuid, "starting" | "stopping" | "restarting">>({});
  query = $state("");

  #subscribers = 0;
  #unlisten: (() => void) | null = null;
  #timer: ReturnType<typeof setInterval> | null = null;

  get rows(): ServiceRow[] {
    return this.records
      .filter((r) => !r.deleted && r.data)
      .map((r) => ({ id: r.id, rev: r.rev, def: r.data as LocalServiceDef, runtime: this.runtimes[r.id] }));
  }

  get shown(): ServiceRow[] {
    const q = this.query.trim().toLowerCase();
    return q ? this.rows.filter((r) => `${r.def.name} ${r.def.type} ${r.runtime?.address ?? ""}`.toLowerCase().includes(q)) : this.rows;
  }

  get selected(): ServiceRow | null {
    return this.rows.find((r) => r.id === this.selectedId) ?? null;
  }

  get runningCount(): number {
    return this.rows.filter((r) => stateOf(r.runtime) === "running").length;
  }

  async load() {
    try {
      this.records = await api.localServices.list();
      this.runtimes = await api.localServices.runtimes();
    } catch (e) {
      ui.notify("error", errorMessage(e));
    }
    this.loaded = true;
  }

  /** Listen for state changes and poll the selected service. Returns the function that stops. Reference counted. */
  async subscribe(): Promise<() => void> {
    this.#subscribers++;
    if (this.#subscribers === 1) {
      void this.load();
      this.#unlisten = await api.localServices.onStatus(({ id, runtime }) => this.#onStatus(id, runtime));
      this.#timer = setInterval(() => void this.poll(), POLL_MS);
    }
    return () => {
      this.#subscribers--;
      if (this.#subscribers === 0) {
        this.#unlisten?.();
        this.#unlisten = null;
        if (this.#timer) clearInterval(this.#timer);
        this.#timer = null;
      }
    };
  }

  #onStatus(id: Uuid, runtime: ServiceRuntime) {
    this.runtimes = { ...this.runtimes, [id]: runtime };
    const p = this.pending[id];
    const s = runtime.status.state;
    if ((p === "starting" || p === "restarting") && (s === "running" || s === "failed")) delete this.pending[id];
    if (p === "stopping" && s === "stopped") delete this.pending[id];
    if (s === "failed") ui.notify("error", runtime.status.state === "failed" ? runtime.status.message : "");
  }

  /** Refresh counters for everything, and the activity of the selected service. */
  async poll() {
    try {
      this.runtimes = await api.localServices.runtimes();
      const id = this.selectedId;
      if (id) {
        this.activity = await api.localServices.activity(id);
        if (this.selectedSeq !== null && !this.entry) await this.openEntry(this.selectedSeq);
      }
    } catch {
      // A missed refresh is not worth a message; the next one tries again.
    }
  }

  async select(id: Uuid | null) {
    this.selectedId = id;
    this.activity = [];
    this.entry = null;
    this.selectedSeq = null;
    if (id) await this.poll();
  }

  async openEntry(seq: number) {
    const id = this.selectedId;
    if (!id) return;
    this.selectedSeq = seq;
    try {
      this.entry = await api.localServices.entry(id, seq);
    } catch (e) {
      ui.notify("error", errorMessage(e));
    }
  }

  async save(id: Uuid | null, def: LocalServiceDef): Promise<Uuid | null> {
    try {
      const rev = id ? (this.records.find((r) => r.id === id)?.rev ?? null) : null;
      const saved = await api.localServices.save(id, rev, def);
      await this.load();
      return saved.id;
    } catch (e) {
      ui.notify("error", errorMessage(e));
      return null;
    }
  }

  async #run(id: Uuid, kind: "starting" | "stopping" | "restarting", call: () => Promise<void>) {
    if (this.pending[id]) return;
    this.pending[id] = kind;
    try {
      await call();
    } catch (e) {
      ui.notify("error", errorMessage(e));
    } finally {
      // A refused start (conflict, bad folder) comes back as an error and a failed status; it must not stay pending.
      if (kind === "stopping" || this.runtimes[id]?.status.state !== "starting") delete this.pending[id];
      await this.poll();
    }
  }

  start(id: Uuid) {
    return this.#run(id, "starting", () => api.localServices.start(id));
  }
  stop(id: Uuid) {
    return this.#run(id, "stopping", () => api.localServices.stop(id));
  }
  restart(id: Uuid) {
    return this.#run(id, "restarting", () => api.localServices.restart(id));
  }

  async clearActivity(id: Uuid) {
    await api.localServices.clear(id);
    this.activity = [];
    this.entry = null;
    this.selectedSeq = null;
  }

  async remove(id: Uuid) {
    const row = this.rows.find((r) => r.id === id);
    if (!row) return;
    const running = stateOf(row.runtime) === "running";
    if (!(await ask(`Delete "${row.def.name}"?${running ? " It is running and will be stopped." : ""} Its saved settings are removed; nothing else is touched.`, { title: "Delete service", confirm: "Delete", danger: true }))) return;
    try {
      await api.localServices.delete(id, row.rev);
      if (this.selectedId === id) await this.select(null);
      await this.load();
    } catch (e) {
      ui.notify("error", errorMessage(e));
    }
  }
}

export const localServices = new LocalServicesStore();
