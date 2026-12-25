// What the Intelligence page holds while the vault is open. Answers are kept in memory only, are never sent back to a
// provider, and are forgotten on lock.
import * as api from "$lib/api";
import { errorMessage } from "$lib/types";
import type { HostReport, Preview, Question, Settings, SettingsView } from "$lib/intelligence";

export type IntelTab = "overview" | "timeline" | "assistant" | "providers" | "privacy" | "mcp" | "activity";

export interface Turn {
  question: string;
  answer: string;
  references: [string, string][];
  provider: string;
}

class Intelligence {
  tab = $state<IntelTab>("overview");
  view = $state<SettingsView | null>(null);
  reports = $state<HostReport[]>([]);
  selected = $state<string[]>([]);
  collecting = $state(false);
  preview = $state<Preview | null>(null);
  /** The question the preview was built from, for the history. */
  asked = $state("");
  sending = $state(false);
  partial = $state("");
  turns = $state<Turn[]>([]);
  error = $state<string | null>(null);
  /** Raised on lock, so that a reply already on its way is dropped. */
  #epoch = 0;

  get settings(): Settings | null {
    return this.view?.settings ?? null;
  }

  async #try(work: () => Promise<void>) {
    this.error = null;
    try {
      await work();
    } catch (e) {
      this.error = errorMessage(e);
    }
  }

  async load() {
    await this.#try(async () => {
      const epoch = this.#epoch;
      const [view, reports] = await Promise.all([api.intelligence.settings(), api.intelligence.reports()]);
      if (epoch !== this.#epoch) return;
      this.view = view;
      this.reports = reports;
    });
  }

  async collect() {
    if (!this.selected.length || this.collecting) return;
    this.collecting = true;
    const epoch = this.#epoch;
    await this.#try(async () => {
      const reports = await api.intelligence.collect([...this.selected]);
      if (epoch === this.#epoch) this.reports = reports;
    });
    this.collecting = false;
  }

  async save(change: (s: Settings) => void) {
    if (!this.view) return;
    const next = structuredClone($state.snapshot(this.view.settings)) as Settings;
    change(next);
    await this.#try(async () => {
      this.view = await api.intelligence.save(next);
      // Whatever was on screen was built under the old settings.
      this.preview = null;
    });
  }

  async setKey(providerId: string, key: string | null) {
    await this.#try(async () => {
      this.view = await api.intelligence.setKey(providerId, key);
      this.preview = null;
    });
  }

  /** Build the request and show it. It is sent at once only if the person has switched approval off and has already
   *  approved a request to this destination (the backend decides, and refuses otherwise). */
  async prepare(providerId: string, question: Question, shown: string) {
    this.preview = null;
    await this.#try(async () => {
      const preview = await api.intelligence.prepare(providerId, this.reports.map((r) => r.host_id), question);
      this.preview = preview;
      this.asked = shown;
    });
    if (this.preview && !(this.preview as Preview).requires_approval) await this.send(false);
  }

  async send(approved: boolean) {
    const preview = this.preview;
    if (!preview || this.sending) return;
    const epoch = this.#epoch;
    this.sending = true;
    this.partial = "";
    this.preview = null;
    await this.#try(async () => {
      const answer = await api.intelligence.send(preview.id, approved, (piece) => {
        if (epoch === this.#epoch) this.partial += piece;
      });
      if (epoch !== this.#epoch) return;
      this.turns.push({ question: this.asked, answer: answer.text, references: preview.references, provider: `${preview.provider_name} · ${preview.model}` });
      // The provider may now be marked as reviewed.
      this.view = await api.intelligence.settings();
    });
    // A failed or cancelled reply is not kept half-shown.
    this.partial = "";
    this.sending = false;
  }

  async cancel() {
    await this.#try(() => api.intelligence.cancel());
  }

  reset() {
    this.#epoch += 1;
    this.view = null;
    this.reports = [];
    this.selected = [];
    this.preview = null;
    this.turns = [];
    this.partial = "";
    this.asked = "";
    this.error = null;
    this.tab = "overview";
  }
}

export const intelligence = new Intelligence();
