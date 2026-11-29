// Running a probe or a scan on a host. It goes through the connection SSHVault already keeps for monitoring (open,
// run one script, close): there is no second connection manager here. The functions take the three calls as a
// parameter, so the same code is tested against a local shell.
import { parseProbe, probeScript } from "./probe";
import { parseScan, scanScript, clampLimits } from "./scan";
import type { HostEnvironment, Policy } from "./model";
import type { ScanResult } from "./engine";

export interface Remote {
  open(hostId: string): Promise<string>;
  exec(session: string, script: string, timeoutSecs: number): Promise<{ stdout: string; stderr: string; code: number | null }>;
  close(session: string): Promise<void>;
}

const msg = (e: unknown) => (e instanceof Error ? e.message : typeof e === "string" ? e : ((e as { message?: string })?.message ?? "the host could not be reached"));

async function withSession<T>(r: Remote, hostId: string, signal: AbortSignal | undefined, work: (s: string) => Promise<T>): Promise<T> {
  const session = await r.open(hostId);
  try {
    if (signal?.aborted) throw new Error("cancelled");
    return await work(session);
  } finally {
    await r.close(session).catch(() => {});
  }
}

/** Look at a host, read-only. Nothing is recommended from a probe that did not finish. */
export async function probeHost(r: Remote, hostId: string, now: number, signal?: AbortSignal): Promise<{ env: HostEnvironment } | { error: string }> {
  try {
    const out = await withSession(r, hostId, signal, (s) => r.exec(s, probeScript(), 30));
    const env = parseProbe(out.stdout, hostId, now);
    return env ? { env } : { error: "the host's answer was cut off, so nothing was assumed about it" };
  } catch (e) {
    return { error: msg(e) };
  }
}

/** One scan of one policy with the connection the policy names; the time limit is the policy's own. */
export async function scanPolicy(r: Remote, policy: Policy, signal?: AbortSignal): Promise<ScanResult> {
  try {
    const lim = clampLimits(policy.limits);
    const out = await withSession(r, policy.hostId, signal, (s) => r.exec(s, scanScript(policy), lim.maxSeconds));
    if (signal?.aborted) return { ok: false, error: "cancelled" };
    return { ok: true, out: parseScan(out.stdout) };
  } catch (e) {
    return { ok: false, error: msg(e) };
  }
}
