// A changed watched file is sent on the channels the person switched on (Telegram, Bale, email), through the same
// Notifier as the toast and the system notification. Only File Integrity alerts use it: the host-metrics alerts keep
// the ways they already had, so nothing else starts arriving on a channel. Quiet hours and the lowest severity to send
// are the Notifier's, as for every alert.
import type { Alert } from "$lib/ops/alerts";
import type { NotificationAdapter } from "$lib/ops/notify";

export interface Delivery {
  channel: string;
  error: string | null;
}
export type SendAlert = (alert: { target: string; rule: string; summary: string; critical: boolean }) => Promise<Delivery[]>;

export function channelAdapter(send: SendAlert, onFailure: (message: string) => void): NotificationAdapter {
  return {
    id: "fim-channels",
    label: "Telegram, Bale and email (File Integrity)",
    async notify(a: Alert) {
      if (a.kind !== "fim") return;
      const deliveries = await send({ target: a.host, rule: "File Integrity", summary: a.message, critical: a.severity === "critical" });
      // With no channel on there is nothing to send, and the Monitoring page already says so.
      const failed = deliveries.filter((d) => d.error);
      if (failed.length) onFailure(`File Integrity alert not delivered: ${failed.map((d) => `${d.channel}: ${d.error}`).join("; ")}`);
    },
  };
}
