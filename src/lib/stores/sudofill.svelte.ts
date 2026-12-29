// The sudo prompts that can be answered now, one per terminal. The backend decides what is offered and keeps the
// password; this only remembers which offer each pane has, and passes on "fill" or "not now". Nothing here ever holds
// or receives a password.

import type { UnlistenFn } from "@tauri-apps/api/event";
import * as api from "$lib/api";
import { forMe } from "$lib/detach";
import { withFillPassword } from "$lib/secrets.svelte";
import { ui } from "$lib/stores/ui.svelte";
import { errorMessage, type SudoOffer, type SudoOfferEvent } from "$lib/types";

/** The longest user name Linux allows. The name in an offer was printed by the server, so it is cut to that. */
const MAX_USER = 32;

/**
 * How long an offer has to have been up before it can be accepted. The server decides when one appears, so a click or
 * key press that was already on its way must not be taken for a yes. The backend holds to the same.
 */
export const SETTLE_MS = 500;

/** The account a prompt names, fit to show: without control or direction-changing characters, and not too long. */
export function shortUser(user: string): string {
  const chars = [...user.replace(/[\p{Cc}\p{Cf}]/gu, "")];
  return chars.length > MAX_USER ? `${chars.slice(0, MAX_USER).join("")}…` : chars.join("");
}

/** What is kept about a pane that is being followed. */
interface Followed {
  /** Counts what has happened to the pane's offer, so that a late answer to `sync` can tell it is out of date. */
  changed: number;
  /** The offer that has been filled or dismissed. It is not shown again. */
  answered: number | null;
  /** When the offer that is up was first shown. */
  since: number;
}

class SudoFillStore {
  offers = $state<Record<string, SudoOffer>>({});
  /** The id of the offer a pane is being filled for, while that call is out. */
  filling = $state<Record<string, number>>({});

  #panes = new Map<string, Followed>();
  #listening: Promise<void> | null = null;
  #unlisten: UnlistenFn | null = null;

  /** Follow a pane's offers. Resolves once events are being heard; a failure to listen is tried again next time. */
  watch(paneId: string): Promise<void> {
    if (!this.#panes.has(paneId)) this.#panes.set(paneId, { changed: 0, answered: null, since: 0 });
    this.#listening ??= api.sudoFill.onOffer(forMe<SudoOfferEvent>((e) => this.#offered(e))).then(
      (unlisten) => void (this.#unlisten = unlisten),
      () => void (this.#listening = null),
    );
    return this.#listening;
  }

  #offered(e: SudoOfferEvent) {
    const pane = this.#panes.get(e.pane_id);
    if (!pane) return;
    pane.changed++;
    this.#show(e.pane_id, pane, e.offer);
  }

  #show(paneId: string, pane: Followed, offer: SudoOffer | null) {
    if (!offer) delete this.offers[paneId];
    else if (offer.id !== pane.answered) {
      if (this.offers[paneId]?.id !== offer.id) pane.since = performance.now();
      this.offers[paneId] = offer;
    }
  }

  /** Ask what a pane has now, for a window that has just taken its terminal over. An event that arrives first wins. */
  async sync(paneId: string) {
    const pane = this.#panes.get(paneId);
    if (!pane) return;
    const before = pane.changed;
    let offer: SudoOffer | null;
    try {
      offer = await api.sudoFill.current(paneId);
    } catch {
      return; // Nothing to show: the next prompt is announced as usual.
    }
    if (this.#panes.get(paneId) !== pane || pane.changed !== before) return;
    this.#show(paneId, pane, offer);
  }

  /**
   * Answer the pane's offer with the saved password, once: there is no second try, whatever happens. False when the
   * pane has no offer, so that a shortcut can let its key through.
   */
  fill(paneId: string): boolean {
    const pane = this.#panes.get(paneId);
    const offer = this.offers[paneId];
    if (!pane || !offer) return false;
    if (this.filling[paneId] === offer.id || performance.now() - pane.since < SETTLE_MS) return true;
    pane.changed++;
    pane.answered = offer.id;
    this.filling[paneId] = offer.id;
    void this.#send(paneId, offer);
    return true;
  }

  async #send(paneId: string, offer: SudoOffer) {
    try {
      const reason = `Fill ${shortUser(offer.login)}'s sudo password`;
      if (!(await withFillPassword(reason, (password) => api.sudoFill.fill(paneId, offer.id, password)))) {
        // Cancelled, so nothing was answered: the offer stays for as long as it stands.
        const pane = this.#panes.get(paneId);
        if (pane?.answered === offer.id) pane.answered = null;
        if (this.filling[paneId] === offer.id) delete this.filling[paneId];
        return;
      }
    } catch (e) {
      ui.notify("error", `The sudo password was not filled: ${errorMessage(e)}`);
    }
    if (this.filling[paneId] === offer.id) delete this.filling[paneId];
    // A newer offer may have arrived while the call was out; that one stays.
    if (this.offers[paneId]?.id === offer.id) delete this.offers[paneId];
  }

  dismiss(paneId: string) {
    const pane = this.#panes.get(paneId);
    const offer = this.offers[paneId];
    if (!pane || !offer) return;
    pane.changed++;
    pane.answered = offer.id;
    delete this.offers[paneId];
    // The pill is gone either way; the backend's offer ends by itself if this does not reach it.
    void api.sudoFill.dismiss(paneId, offer.id).catch(() => {});
  }

  /** The session ended or is being replaced: its offer means nothing now, and a new one counts its ids afresh. */
  clear(paneId: string) {
    const pane = this.#panes.get(paneId);
    if (!pane) return;
    pane.changed++;
    pane.answered = null;
    delete this.offers[paneId];
    delete this.filling[paneId];
  }

  /** The pane is going away. */
  close(paneId: string) {
    this.clear(paneId);
    this.#panes.delete(paneId);
  }

  /** Stop listening and forget every pane (tests). */
  reset() {
    for (const id of [...this.#panes.keys()]) this.close(id);
    this.#unlisten?.();
    this.#unlisten = null;
    this.#listening = null;
  }
}

export const sudofill = new SudoFillStore();
