// Learning what a host is, read-only, before anything is recommended: its system, what is installed, and which of the
// places the templates look at exist and can be read by the account that will scan. Installed is judged from programs
// and files, never from what is running (a stopped service is still installed). Nothing is written, and no file is
// opened beyond checking that it is there.
import { shq } from "$lib/ops/quote";
import type { DetectionStatus, HostEnvironment, PathProbe } from "./model";
import { TEMPLATES } from "./templates";

/** Every program the templates use as evidence of a service. */
export const PROBE_BINS = [...new Set(TEMPLATES.flatMap((t) => t.evidence?.bins ?? []))].sort();

/** Every place the templates look, and the folders their discovery rules search. */
export const PROBE_PATHS = [...new Set(TEMPLATES.flatMap((t) => [...t.candidates, ...(t.evidence?.paths ?? []), ...t.discover.map((d) => `${d.dir}/`)]))].sort();

const RULES = TEMPLATES.flatMap((t) => t.discover.map((d) => ({ key: `${t.id}#${d.dir}`, ...d })));

export function probeScript(): string {
  const L: string[] = [
    "LC_ALL=C; export LC_ALL",
    `printf 'KERNEL\\t%s\\n' "$(uname -s 2>/dev/null)"`,
    // Parsed, not sourced: /etc/os-release is read as text.
    `[ -r /etc/os-release ] && awk -F= '$1=="ID"||$1=="VERSION_ID"||$1=="PRETTY_NAME"{v=$0; sub(/^[^=]*=/,"",v); gsub(/"/,"",v); printf "OS\\t%s\\t%s\\n",$1,v}' /etc/os-release 2>/dev/null`,
    `if [ -d /run/systemd/system ]; then printf 'INIT\\tsystemd\\n'; else printf 'INIT\\t%s\\n' "$(ps -p 1 -o comm= 2>/dev/null | tr -d ' ')"; fi`,
    `printf 'UID\\t%s\\t%s\\n' "$(id -u 2>/dev/null)" "$(id -un 2>/dev/null)"`,
    `h=; for t in sha256sum shasum openssl; do command -v $t >/dev/null 2>&1 && { h=$t; break; }; done; printf 'HASH\\t%s\\n' "$h"`,
    `for b in ${PROBE_BINS.map(shq).join(" ")}; do printf 'BIN\\t%s\\t%s\\n' "$b" "$(command -v "$b" 2>/dev/null | head -n 1)"; done`,
    // Existence is asked with stat, so "not there" and "not allowed to see" are told apart by what stat says.
    `for p in ${PROBE_PATHS.map(shq).join(" ")}; do out=$(stat -L -c %F -- "$p" 2>&1); rc=$?; r=0; [ -r "$p" ] && r=1; printf 'PATH\\t%s\\t%s\\t%s\\t%s\\n' "$p" "$rc" "$(printf %s "$out" | head -n 1 | tr '\\t\\n' '  ')" "$r"; done`,
  ];
  RULES.forEach((r, i) => {
    L.push(`find ${shq(r.dir)} -maxdepth ${r.depth} -type f -name ${shq(r.name)} ! -name '*[![:print:]]*' 2>/dev/null | head -n 50 | while IFS= read -r f; do printf 'FOUND\\t${i}\\t%s\\n' "$f"; done`);
  });
  L.push("printf 'END\\n'");
  return L.join("\n");
}

/** What `stat -c %F` said, as a kind. */
function kindOf(rc: number, msg: string): PathProbe["kind"] {
  if (rc === 0) {
    if (/directory/.test(msg)) return "dir";
    if (/regular/.test(msg)) return "file";
    return "other";
  }
  if (/Permission denied/i.test(msg)) return "denied";
  if (/No such file/i.test(msg)) return "none";
  return "unknown";
}

export function parseProbe(out: string, hostId: string, at: number): HostEnvironment | null {
  if (!/^END$/m.test(out)) return null;
  const env: HostEnvironment = { at, hostId, kernel: "", os: { status: "unknown", id: "", version: "", pretty: "" }, init: "", uid: null, user: "", hashTool: null, bins: {}, paths: {}, found: {} };
  for (const line of out.split("\n")) {
    const f = line.split("\t");
    switch (f[0]) {
      case "KERNEL":
        env.kernel = (f[1] ?? "").trim().toLowerCase();
        break;
      case "OS":
        if (f[1] === "ID") env.os.id = f[2] ?? "";
        else if (f[1] === "VERSION_ID") env.os.version = f[2] ?? "";
        else if (f[1] === "PRETTY_NAME") env.os.pretty = f[2] ?? "";
        break;
      case "INIT":
        env.init = (f[1] ?? "").trim();
        break;
      case "UID": {
        const n = Number(f[1]);
        env.uid = Number.isInteger(n) ? n : null;
        env.user = (f[2] ?? "").trim();
        break;
      }
      case "HASH":
        env.hashTool = (f[1] ?? "").trim() || null;
        break;
      case "BIN":
        if (f[1]) env.bins[f[1]] = f[2]?.trim() ? "detected" : "not_detected";
        break;
      case "PATH": {
        if (!f[1]) break;
        env.paths[f[1]] = { kind: kindOf(Number(f[2]), f[3] ?? ""), readable: f[4]?.trim() === "1" };
        break;
      }
      case "FOUND": {
        const rule = RULES[Number(f[1])];
        if (rule && f[2]) (env.found[rule.key] ??= []).push(f[2]);
        break;
      }
    }
  }
  env.os.status = env.kernel === "linux" ? (env.os.id ? "detected" : "unknown") : env.kernel ? "unsupported" : "unknown";
  return env;
}

/**
 * Whether a service looks installed, from the program being on the PATH or its files being there. A folder that exists
 * but cannot be listed counts as evidence of a different kind: `permission_denied`, never "not installed".
 */
export function evidenceOf(env: HostEnvironment, ev: { bins: string[]; paths: string[] } | null): DetectionStatus {
  if (!ev) return "detected";
  if (env.os.status === "unsupported") return "unsupported";
  if (ev.bins.some((b) => env.bins[b] === "detected")) return "detected";
  const probes = ev.paths.map((p) => env.paths[p]).filter((p): p is PathProbe => !!p);
  if (probes.some((p) => p.kind === "dir" || p.kind === "file")) return "detected";
  if (probes.some((p) => p.kind === "denied")) return "permission_denied";
  if (probes.length === 0 && ev.bins.every((b) => !(b in env.bins))) return "unknown";
  if (probes.some((p) => p.kind === "unknown")) return "unknown";
  return "not_detected";
}
