// Scanning a host's files over the connection SSHVault already keeps for monitoring. The script only looks: stat, find,
// readlink and a SHA-256 tool, all run on the host so a file's content is never sent here, whichever file it is
// (/etc/shadow included). Paths reach it only as single-quoted words after being checked, so they are data and never
// part of a command. Whatever it prints is read back into structured results; nothing downstream parses text.
import { shq } from "$lib/ops/quote";
import type { Entry, EntryType, Limits, Observed, Policy, PolicyPath } from "./model";
import { HARD_LIMITS } from "./model";

// -- what may be watched ---------------------------------------------------------------------------------------------

/** A place the page will not scan: virtual files that change all the time and say nothing about the system's state. */
const VIRTUAL = ["/proc", "/sys", "/dev", "/run"];

export interface PathCheck {
  /** Why it cannot be used at all. */
  error: string | null;
  /** Needs the person to say they mean it (a very broad scan). */
  broad: string | null;
}

/** An absolute path with no control characters, no `..`, and not inside a virtual filesystem. */
export function checkPath(p: PolicyPath): PathCheck {
  const path = p.path;
  if (!path.startsWith("/")) return { error: "A path starts with /.", broad: null };
  if (path.length > 4096) return { error: "That path is too long.", broad: null };
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f]/.test(path)) return { error: "A path cannot contain line breaks, tabs or other control characters.", broad: null };
  if (path.split("/").includes("..")) return { error: "A path cannot contain `..`.", broad: null };
  if (VIRTUAL.some((v) => path === v || path.startsWith(`${v}/`))) return { error: "Virtual folders such as /proc, /sys, /dev and /run change all the time, so they are not watched.", broad: null };
  for (const pat of [...p.include, ...p.exclude]) {
    // eslint-disable-next-line no-control-regex
    if (!pat || pat.length > 200 || /[\u0000-\u001f\u007f/]/.test(pat)) return { error: "A pattern is a file name such as *.conf, without a / or control characters.", broad: null };
  }
  const parts = path.split("/").filter(Boolean);
  const broad = p.kind === "dir" && (p.recursive || p.depth > 1) && parts.length <= 1 ? "That is a whole top-level folder, and looking inside every folder below it can take a long time and read a great deal." : null;
  return { error: null, broad };
}

export function clampLimits(l: Limits): Limits {
  const c = (v: number, max: number, min = 1) => Math.min(max, Math.max(min, Math.floor(Number.isFinite(v) ? v : min)));
  return { maxFiles: c(l.maxFiles, HARD_LIMITS.maxFiles), maxDepth: c(l.maxDepth, HARD_LIMITS.maxDepth), maxFileMb: c(l.maxFileMb, HARD_LIMITS.maxFileMb), maxSeconds: c(l.maxSeconds, HARD_LIMITS.maxSeconds, 5) };
}

// -- the script ------------------------------------------------------------------------------------------------------

/** Words that must never appear in a scan script: it only reads. Used by the tests. */
export const FORBIDDEN = ["sudo", "su ", "rm ", "mv ", "cp ", "chmod", "chown", "tee ", "dd ", "curl", "wget", "nc ", "mkfifo", "kill", "eval", "systemctl", "apt", "yum", "dnf"];

export function scanScript(policy: Pick<Policy, "paths" | "limits">): string {
  const lim = clampLimits(policy.limits);
  const maxBytes = lim.maxFileMb * 1024 * 1024;
  const L: string[] = [
    "LC_ALL=C; export LC_ALL",
    `MAXB=${maxBytes}`,
    // One SHA-256 tool, picked on the host; none means no content hashes, which the scan says rather than hides.
    `H=; for t in sha256sum shasum openssl; do command -v $t >/dev/null 2>&1 && { H=$t; break; }; done`,
    `clean() { tr '\\t\\r' '  ' | tr -d '\\n'; }`,
    // sha <file> prints the digest, or nothing.
    `sha() { case $H in sha256sum) sha256sum -- "$1" 2>/dev/null | cut -d' ' -f1;; shasum) shasum -a 256 -- "$1" 2>/dev/null | cut -d' ' -f1;; openssl) openssl dgst -sha256 "$1" 2>/dev/null | awk '{print $NF}';; esac; }`,
    // one <path>: print one line saying what it is, or that it is not there, or why it cannot be looked at.
    `one() { f=$1; out=$(stat -c '%F|%s|%a|%u|%g|%Y' -- "$f" 2>&1); rc=$?;`,
    `  if [ $rc -ne 0 ]; then case $out in *'No such file'*) printf 'M\\t%s\\n' "$f";; *) printf 'U\\t%s\\t%s\\n' "$f" "$(printf %s "$out" | head -n 1 | clean)";; esac; return; fi`,
    `  ty=\${out%%|*}; rest=\${out#*|}; sz=\${rest%%|*}; rest=\${rest#*|}; md=\${rest%%|*}; rest=\${rest#*|}; ui=\${rest%%|*}; rest=\${rest#*|}; gi=\${rest%%|*}; mt=\${rest#*|}`,
    `  case $ty in 'symbolic link') k=symlink;; directory) k=dir;; 'regular file'|'regular empty file') k=file;; *) k=other;; esac`,
    `  sh=-; note=; tg=-`,
    `  if [ $k = symlink ]; then tg=$(readlink -- "$f" 2>/dev/null | clean); [ -n "$tg" ] || tg=-`,
    `  elif [ $k = file ]; then`,
    `    if [ -z "$H" ]; then note=notool`,
    `    elif [ ! -r "$f" ]; then note=denied`,
    `    elif [ "$sz" -gt $MAXB ] 2>/dev/null; then note=toolarge`,
    `    else d=$(sha "$f"); if [ \${#d} -eq 64 ]; then sh=$d; else note=failed; fi; fi`,
    `  fi`,
    `  printf 'E\\t%s\\t%s\\t%s\\t%s\\t%s\\t%s\\t%s\\t%s\\t%s\\t%s\\n' "$f" "$k" "$sz" "$md" "$ui" "$gi" "$mt" "$sh" "$tg" "$note"; }`,
  ];
  for (const p of policy.paths) {
    L.push(`one ${shq(p.path)}`);
    if (p.kind === "dir") {
      const depth = Math.max(1, Math.min(p.recursive ? lim.maxDepth : 1, p.depth > 0 ? p.depth : 1, HARD_LIMITS.maxDepth));
      const incl = p.include.length ? ` \\( ${p.include.map((x) => `-name ${shq(x)}`).join(" -o ")} \\)` : "";
      const excl = p.exclude.map((x) => ` ! -name ${shq(x)}`).join("");
      // Names with unprintable characters are left out (they could not be told apart in the output) and counted.
      L.push(
        `find ${shq(p.path)} -maxdepth ${depth} \\( -type f -o -type l \\) ! -name '*[![:print:]]*'${excl}${incl} 2>/dev/null | { n=0; t=0; while IFS= read -r f; do n=$((n+1)); [ $n -gt ${lim.maxFiles} ] && { t=1; break; }; one "$f"; done; printf 'N\\t%s\\t%s\\t%s\\n' ${shq(p.path)} "$n" "$t"; }`,
      );
    }
  }
  L.push("printf 'END\\n'");
  return L.join("\n");
}

// -- reading the output ------------------------------------------------------------------------------------------------

export interface ScanOutput {
  observed: Observed[];
  /** Folders whose listing is complete: a file missing from one of these is deleted, not merely unseen. */
  complete: Set<string>;
  truncated: Set<string>;
  /** The script ran to its last line. Without it the output was cut off and nothing absent can be called deleted. */
  ended: boolean;
}

const num = (s: string | undefined) => {
  const n = Number(s);
  return s !== undefined && s !== "" && s !== "-" && Number.isFinite(n) ? n : null;
};

export function parseScan(out: string): ScanOutput {
  const res: ScanOutput = { observed: [], complete: new Set(), truncated: new Set(), ended: false };
  const NOTE: Record<string, string> = {
    notool: "this host has no SHA-256 tool",
    denied: "this account cannot read the file, so its content cannot be checked",
    toolarge: "the file is larger than the size limit, so its content was not hashed",
    failed: "the content could not be hashed",
  };
  for (const line of out.split("\n")) {
    const f = line.split("\t");
    if (f[0] === "END") res.ended = true;
    else if (f[0] === "M" && f[1]) res.observed.push({ state: "missing", path: f[1] });
    else if (f[0] === "U" && f[1]) res.observed.push({ state: "unavailable", path: f[1], why: /Permission denied/i.test(f[2] ?? "") ? "permission denied" : (f[2] ?? "could not be inspected") || "could not be inspected" });
    else if (f[0] === "N" && f[1]) (f[3]?.trim() === "1" ? res.truncated : res.complete).add(f[1]);
    else if (f[0] === "E" && f[1]) {
      const type: EntryType = f[2] === "file" || f[2] === "dir" || f[2] === "symlink" ? f[2] : "other";
      const entry: Entry = {
        path: f[1],
        type,
        size: num(f[3]),
        mode: f[4] && /^[0-7]+$/.test(f[4]) ? f[4] : null,
        uid: num(f[5]),
        gid: num(f[6]),
        mtime: num(f[7]),
        sha256: f[8] && /^[0-9a-f]{64}$/.test(f[8]) ? f[8] : null,
        target: f[9] && f[9] !== "-" ? f[9] : null,
      };
      const note = (f[10] ?? "").trim();
      res.observed.push(note ? { state: "nohash", entry, why: NOTE[note] ?? note } : { state: "ok", entry });
    }
  }
  return res;
}
