// A change becomes an alert in the list SSHVault already has (toast, system notification, the Alerts tab, and every way
// it is sent on): there is no second alerting system. The same exact state is one alert; the dedupe key is the event's
// fingerprint, so a scan that sees it again adds to its count instead of announcing it twice.
import type { Alert, Severity } from "$lib/ops/alerts";
import type { CategoryId, FimEvent, FimSeverity } from "./model";
import { kindText } from "./events";

const TITLE: Record<CategoryId, string> = {
  account: "Sensitive account file changed",
  ssh: "SSH configuration changed",
  admin: "Administrator access configuration changed",
  services: "Service configuration changed",
  cron: "Scheduled task configuration changed",
  web: "Web server configuration changed",
  database: "Database configuration changed",
  container: "Container configuration changed",
  custom: "Watched file changed",
};

/** The shared list has two levels of concern; Critical stays critical and the rest are warnings. */
export const alertSeverity = (s: FimSeverity): Severity => (s === "critical" ? "critical" : "warning");

const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

export function fimAlert(e: FimEvent, category: CategoryId, hostName: string, id: number): Alert {
  const what = e.kinds.map(kindText).join(", ");
  const window = e.lastUnchangedAt ? ` It matched the baseline at ${clock(e.lastUnchangedAt)} and differed at ${clock(e.firstDetectedAt)}.` : ` Detected at ${clock(e.firstDetectedAt)}.`;
  return {
    id,
    at: e.firstDetectedAt,
    hostId: e.hostId,
    host: hostName,
    kind: "fim",
    severity: alertSeverity(e.severity),
    // No exact modification time and no actor: a scan only sees that the state differs from what was approved.
    message: `${TITLE[category]}: ${e.path} (${what}) since its approved baseline.${window} Who changed it is not known.`,
    quiet: false,
    ack: null,
    key: `fim:${e.policyId}:${e.path}:${e.fingerprint}`,
  };
}
