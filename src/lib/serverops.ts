// Saves what a grouping change decided (see servers.ts). Each member is its own record, saved one at a time, so a failure
// part-way leaves the rest as they were; the server's name and default are settled by a fixed rule on read, so a
// half-finished change still shows as one coherent server.
import type { Patch } from "./servers";
import { ui } from "$lib/stores/ui.svelte";
import { vaultStore } from "$lib/stores/vault.svelte";
import { errorMessage } from "./types";

export async function applyPatches(patches: Patch[], done?: string): Promise<boolean> {
  let n = 0;
  try {
    for (const p of patches) {
      await vaultStore.saveHost(p.id, p.data);
      n++;
    }
    if (done) ui.notify("info", done);
    return true;
  } catch (e) {
    ui.notify("error", `${errorMessage(e)}${patches.length > 1 ? ` (${n} of ${patches.length} saved)` : ""}`);
    return false;
  }
}
