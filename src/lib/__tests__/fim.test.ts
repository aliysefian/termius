// @ts-nocheck: runs the generated scripts with Node's child_process against a real temporary folder.
import { execFileSync } from "node:child_process";
import { chmodSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { candidateFrom, compare, diffEntry } from "../fim/compare";
import { categoryCoverage, isFresh, policyCoverage } from "../fim/coverage";
import { acknowledge, applyFindings, fingerprint, resolve } from "../fim/events";
import { emptyState, ALL_CHECKS, DEFAULT_LIMITS, type Entry, type HostEnvironment, type Policy } from "../fim/model";
import { PROBE_PATHS, evidenceOf, parseProbe, probeScript } from "../fim/probe";
import { pathsFor, policyFrom, recommend, summarize } from "../fim/recommend";
import { FORBIDDEN, checkPath, clampLimits, parseScan, scanScript } from "../fim/scan";
import { CATEGORIES, PROFILES, TEMPLATES, clampInterval, templateById } from "../fim/templates";

const sh = (script: string) => execFileSync("sh", ["-c", script], { encoding: "utf8" });
const path = (p: string, o = {}) => ({ path: p, kind: "file", recursive: false, depth: 1, include: [], exclude: [], custom: false, ...o });
const policy = (paths, o = {}): Policy => ({ id: "p1", hostId: "h1", name: "t", category: "ssh", customized: false, severity: "critical", intervalSecs: 300, checks: ALL_CHECKS, paths, limits: DEFAULT_LIMITS, enabled: true, createdAt: 1, ...o });

describe("templates", () => {
  it("each has an id, a version, a reason a person can read, and only absolute places to look", () => {
    const ids = new Set();
    for (const t of TEMPLATES) {
      expect(ids.has(t.id), t.id).toBe(false);
      ids.add(t.id);
      expect(t.version).toBeGreaterThanOrEqual(1);
      expect(t.why.length).toBeGreaterThan(20);
      expect(t.platforms).toContain("linux");
      for (const c of t.candidates) expect(c.startsWith("/"), c).toBe(true);
      expect(CATEGORIES.some((c) => c.id === t.category)).toBe(true);
    }
    expect(CATEGORIES.every((c) => TEMPLATES.some((t) => t.category === c.id))).toBe(true);
  });
  it("does not hardcode PostgreSQL's config to one location: it looks for it", () => {
    const pg = templateById("database-postgresql");
    expect(pg.candidates).toEqual([]);
    expect(pg.discover.length).toBeGreaterThan(1);
  });
  it("proposes Essential for three categories and Recommended for all of them, and keeps intervals in bounds", () => {
    expect(PROFILES.find((p) => p.id === "essential").categories).toEqual(["account", "ssh", "admin"]);
    expect(PROFILES.find((p) => p.id === "recommended").categories.length).toBe(8);
    expect(clampInterval(5)).toBe(60);
    expect(clampInterval(10 ** 9)).toBe(86400);
    expect(clampInterval(NaN)).toBe(300);
  });
});

describe("path rules", () => {
  it("accepts an ordinary path and refuses what could not be one, or must not be scanned", () => {
    expect(checkPath(path("/etc/ssh/sshd_config")).error).toBeNull();
    for (const bad of ["etc/passwd", "/etc/../etc/passwd", "/etc/a\nb", "/etc/a\tb", "/proc/1/status", "/sys", "/dev/sda", "/run/x"]) expect(checkPath(path(bad)).error, bad).not.toBeNull();
    expect(checkPath(path("/etc/x", { include: ["a/b"] })).error).not.toBeNull();
    expect(checkPath(path("/etc/x", { exclude: ["*.log"] })).error).toBeNull();
  });
  it("asks for an acknowledgement before a whole top-level folder is searched", () => {
    expect(checkPath(path("/var", { kind: "dir", recursive: true, depth: 5 })).broad).not.toBeNull();
    expect(checkPath(path("/var/www", { kind: "dir", recursive: true, depth: 5 })).broad).toBeNull();
    expect(checkPath(path("/etc", { kind: "dir" })).broad).toBeNull();
  });
  it("keeps limits within hard bounds", () => {
    const l = clampLimits({ maxFiles: 10 ** 9, maxDepth: 99, maxFileMb: -1, maxSeconds: 10 ** 6 });
    expect(l.maxFiles).toBeLessThanOrEqual(5000);
    expect(l.maxDepth).toBeLessThanOrEqual(8);
    expect(l.maxFileMb).toBeGreaterThanOrEqual(1);
    expect(l.maxSeconds).toBeLessThanOrEqual(120);
  });
});

describe("the scripts only look, and take paths as data", () => {
  const scripts = [probeScript(), scanScript(policy([path("/etc/passwd"), path("/etc/ssh", { kind: "dir" })]))];
  it("contain nothing that writes, installs, escalates or reaches the network", () => {
    // Quoted words are data (paths such as /etc/sudoers); what is left is the commands.
    for (const s of scripts) for (const w of FORBIDDEN) expect(s.replace(/'[^']*'/g, "''").includes(w), `${w}`).toBe(false);
  });
  it("only redirect to /dev/null or stderr merged into a captured variable", () => {
    for (const s of scripts) {
      const redirects = [...s.matchAll(/(\d?>>?)\s*(\S+)/g)].map((m) => m[2]);
      expect(redirects.map((r) => r.replace(/[)";]+$/, "")).filter((r) => !(r === "/dev/null" || r.startsWith("&")))).toEqual([]);
    }
  });
  it("quote a hostile path so it stays a word", () => {
    const evil = "/tmp/a'; echo pwned #";
    const s = scanScript(policy([path(evil)]));
    expect(s).toContain(`'/tmp/a'\\''; echo pwned #'`);
    // Run for real: nothing is executed, the path is reported as not there.
    const parsed = parseScan(sh(s));
    expect(parsed.observed).toEqual([{ state: "missing", path: evil }]);
  });
});

describe("scanning a real folder", () => {
  function sandbox() {
    const dir = mkdtempSync(join(tmpdir(), "fim-"));
    writeFileSync(join(dir, "sshd_config"), "PermitRootLogin no\n");
    chmodSync(join(dir, "sshd_config"), 0o600);
    mkdirSync(join(dir, "conf.d"));
    writeFileSync(join(dir, "conf.d", "a.conf"), "a\n");
    writeFileSync(join(dir, "conf.d", "b.conf"), "b\n");
    return dir;
  }
  const paths = (dir) => [path(join(dir, "sshd_config")), path(join(dir, "conf.d"), { kind: "dir" }), path(join(dir, "gone.conf"))];
  const run = (dir, ps = paths(dir), o = {}) => parseScan(sh(scanScript(policy(ps, o))));

  it("reads metadata and a SHA-256 computed on the host, and lists a folder's files", () => {
    const dir = sandbox();
    const r = run(dir);
    expect(r.ended).toBe(true);
    const ent = (p) => r.observed.find((o) => o.entry?.path === join(dir, p))?.entry;
    expect(ent("sshd_config").sha256).toMatch(/^[0-9a-f]{64}$/);
    expect(ent("sshd_config").mode).toBe("600");
    expect(ent("sshd_config").type).toBe("file");
    expect(ent("conf.d").type).toBe("dir");
    expect(ent("conf.d/a.conf").sha256).toMatch(/^[0-9a-f]{64}$/);
    expect(r.observed.some((o) => o.state === "missing" && o.path === join(dir, "gone.conf"))).toBe(true);
    expect(r.complete.has(join(dir, "conf.d"))).toBe(true);
    rmSync(dir, { recursive: true });
  });
  it("does not follow a symbolic link: it reports the link and where it points", () => {
    const dir = sandbox();
    symlinkSync("/etc/passwd", join(dir, "conf.d", "link.conf"));
    const e = run(dir).observed.find((o) => o.entry?.path === join(dir, "conf.d/link.conf")).entry;
    expect(e.type).toBe("symlink");
    expect(e.target).toBe("/etc/passwd");
    expect(e.sha256).toBeNull();
    rmSync(dir, { recursive: true });
  });
  it("leaves out and counts nothing it cannot tell apart, and stops a folder at its file limit", () => {
    const dir = sandbox();
    for (let i = 0; i < 12; i++) writeFileSync(join(dir, "conf.d", `f${i}.conf`), String(i));
    const r = run(dir, [path(join(dir, "conf.d"), { kind: "dir" })], { limits: { ...DEFAULT_LIMITS, maxFiles: 5 } });
    expect(r.truncated.has(join(dir, "conf.d"))).toBe(true);
    expect(r.observed.filter((o) => o.entry?.type === "file").length).toBe(5);
    rmSync(dir, { recursive: true });
  });
  it("honours include and exclude patterns", () => {
    const dir = sandbox();
    const r = run(dir, [path(join(dir, "conf.d"), { kind: "dir", exclude: ["b.*"] })]);
    const names = r.observed.map((o) => o.entry?.path).filter(Boolean);
    expect(names).toContain(join(dir, "conf.d/a.conf"));
    expect(names).not.toContain(join(dir, "conf.d/b.conf"));
    rmSync(dir, { recursive: true });
  });
  it("says a file is too large to hash rather than hashing it or pretending", () => {
    const dir = sandbox();
    writeFileSync(join(dir, "big"), "x".repeat(2 * 1024 * 1024));
    const r = run(dir, [path(join(dir, "big"))], { limits: { ...DEFAULT_LIMITS, maxFileMb: 1 } });
    expect(r.observed[0].state).toBe("nohash");
    expect(r.observed[0].entry.sha256).toBeNull();
    rmSync(dir, { recursive: true });
  });
  it("reports a read-only account's unreadable file as a gap, not as unchanged", () => {
    if (process.getuid?.() === 0) return; // root reads everything
    const dir = sandbox();
    chmodSync(join(dir, "sshd_config"), 0o000);
    const r = run(dir, [path(join(dir, "sshd_config"))]);
    expect(r.observed[0].state).toBe("nohash");
    expect(r.observed[0].why).toMatch(/cannot read/);
    chmodSync(join(dir, "sshd_config"), 0o600);
    rmSync(dir, { recursive: true });
  });
  it("cuts off at the timeout without an END line, and says so", () => {
    expect(parseScan("E\t/x\tfile\t1\t644\t0\t0\t1\t-\t-\t\n").ended).toBe(false);
  });
});

describe("the whole workflow: baseline, change, scan again, and what is kept", () => {
  it("detects each kind of change once, ignores failed scans, and keeps history", () => {
    const dir = mkdtempSync(join(tmpdir(), "fim-"));
    const f = join(dir, "sshd_config");
    writeFileSync(f, "PermitRootLogin no\n");
    chmodSync(f, 0o600);
    const pol = policy([path(f), path(join(dir, "conf.d"), { kind: "dir" })]);
    mkdirSync(join(dir, "conf.d"));
    const scan = () => parseScan(sh(scanScript(pol)));
    let n = 0;
    const id = () => `e${++n}`;

    // A candidate is not trusted: nothing is compared until it is approved.
    const cand = candidateFrom(scan(), 1, "h1", 1000);
    expect(cand.approvedAt).toBeNull();
    const approved = { ...cand, approvedAt: 1001 };
    expect(compare(approved, pol, scan()).findings).toEqual([]);

    let events = [];
    const verified = {};
    const step = (now) => {
      const c = compare(approved, pol, scan());
      const a = applyFindings(events, pol, c.findings, verified, now, id);
      events = a.events;
      return { c, a };
    };

    // 1. content changes
    writeFileSync(f, "PermitRootLogin yes\n");
    let r = step(2000);
    expect(r.c.findings.map((x) => x.kinds)).toEqual([["content", "size"]]);
    expect(r.a.created.length).toBe(1);
    // 2. nothing changes: the same state is not announced again
    r = step(3000);
    expect(r.a.created.length).toBe(0);
    expect(events[0].seen).toBe(2);
    expect(events[0].firstDetectedAt).toBe(2000);
    // 3. permissions change: a distinct state, a new event
    chmodSync(f, 0o644);
    r = step(4000);
    expect(r.c.findings[0].kinds).toContain("permissions");
    expect(r.a.created.length).toBe(1);
    // 4. a new file appears in the folder
    writeFileSync(join(dir, "conf.d", "evil.conf"), "x");
    r = step(5000);
    expect(r.c.findings.some((x) => x.kinds[0] === "created" && x.path.endsWith("evil.conf"))).toBe(true);
    // 5. the watched file is deleted
    rmSync(f);
    r = step(6000);
    expect(r.c.findings.find((x) => x.path === f).kinds).toEqual(["deleted"]);
    // 6. it comes back as it was: nothing differs from the baseline for it any more
    writeFileSync(f, "PermitRootLogin no\n");
    chmodSync(f, 0o600);
    r = step(7000);
    expect(r.c.findings.find((x) => x.path === f)).toBeUndefined();
    // History stays, acknowledging or resolving does not change the baseline or erase anything.
    const total = events.length;
    events = acknowledge(events, events[0].id, 8000);
    events = resolve(events, events[1].id, 8000);
    expect(events.length).toBe(total);
    expect(events.find((e) => e.state === "resolved").resolvedAt).toBe(8000);
    expect(compare(approved, pol, scan()).findings.length).toBe(1); // still the new file; approving is separate
    rmSync(dir, { recursive: true });
  });
  it("a scan that did not finish or could not read cannot call anything changed or deleted", () => {
    const base = { version: 1, capturedAt: 1, hostId: "h1", approvedAt: 1, gaps: {}, entries: { "/d/a": file("/d/a", "aa"), "/d/b": file("/d/b", "bb") } };
    const pol = { paths: [path("/d", { kind: "dir" })], checks: ALL_CHECKS };
    const cut = { observed: [{ state: "ok", entry: file("/d/a", "aa") }], complete: new Set(), truncated: new Set(["/d"]), ended: true };
    const c = compare(base, pol, cut);
    expect(c.findings).toEqual([]);
    expect(c.unavailable["/d/b"]).toBeTruthy();
    const denied = compare(base, pol, { observed: [{ state: "unavailable", path: "/d/a", why: "permission denied" }, { state: "ok", entry: file("/d/b", "bb") }], complete: new Set(["/d"]), truncated: new Set(), ended: true });
    expect(denied.findings).toEqual([]);
    expect(denied.unavailable["/d/a"]).toBe("permission denied");
    // Missing from a complete listing is a deletion.
    const gone = compare(base, pol, { observed: [{ state: "ok", entry: file("/d/a", "aa") }], complete: new Set(["/d"]), truncated: new Set(), ended: true });
    expect(gone.findings.map((x) => [x.path, x.kinds])).toEqual([["/d/b", ["deleted"]]]);
  });
  it("a file that could not be hashed is not called changed, and a metadata change is still seen", () => {
    const before = file("/f", "aa");
    const nohash = { ...before, sha256: null };
    const c = compare({ version: 1, capturedAt: 1, hostId: "h", approvedAt: 1, gaps: {}, entries: { "/f": before } }, { paths: [path("/f")], checks: ALL_CHECKS }, { observed: [{ state: "nohash", entry: { ...nohash, mode: "666" }, why: "cannot read" }], complete: new Set(), truncated: new Set(), ended: true });
    expect(c.findings[0].kinds).toEqual(["permissions"]);
    expect(c.unavailable["/f"]).toBe("cannot read");
  });
  it("tells types, links and owners apart", () => {
    const a = file("/f", "aa");
    expect(diffEntry(a, { ...a, type: "dir" }, ALL_CHECKS)).toEqual(["type"]);
    expect(diffEntry({ ...a, type: "symlink", target: "/x", sha256: null }, { ...a, type: "symlink", target: "/y", sha256: null }, ALL_CHECKS)).toEqual(["symlink"]);
    expect(diffEntry(a, { ...a, uid: 1000 }, ALL_CHECKS)).toEqual(["ownership"]);
    expect(diffEntry(a, { ...a, uid: 1000 }, { ...ALL_CHECKS, owner: false })).toEqual([]);
  });
  it("the fingerprint is one exact state, whatever order the kinds come in", () => {
    const a = file("/f", "aa");
    expect(fingerprint({ path: "/f", kinds: ["content", "size"], before: a, after: a })).toBe(fingerprint({ path: "/f", kinds: ["size", "content"], before: null, after: a }));
    expect(fingerprint({ path: "/f", kinds: ["deleted"], before: a, after: null })).toContain("gone");
  });
});

function file(p: string, h: string): Entry {
  return { path: p, type: "file", size: 5, mode: "644", uid: 0, gid: 0, mtime: 1, sha256: h.padEnd(64, "0"), target: null };
}

describe("detecting the host", () => {
  it("runs for real: reads this system without writing, ends, and tells a missing path from an unreadable one", () => {
    const env = parseProbe(sh(probeScript()), "h1", 1);
    expect(env).not.toBeNull();
    expect(env.kernel).toBe("linux");
    expect(env.os.status).toBe("detected");
    expect(env.hashTool).toBeTruthy();
    expect(env.paths["/etc/passwd"]).toEqual({ kind: "file", readable: true });
    expect(env.paths["/etc/crontab"]).toBeDefined();
    expect(Object.keys(env.paths).length).toBe(PROBE_PATHS.length);
    expect(Number.isInteger(env.uid)).toBe(true);
  });
  it("is not fooled by output that was cut off", () => {
    expect(parseProbe("KERNEL\tLinux\n", "h", 1)).toBeNull();
  });
});

const env = (over = {}): HostEnvironment => ({ at: 1, hostId: "h1", kernel: "linux", os: { status: "detected", id: "ubuntu", version: "24.04", pretty: "Ubuntu 24.04" }, init: "systemd", uid: 1000, user: "ali", hashTool: "sha256sum", bins: {}, paths: {}, found: {}, ...over });
const P = (kind, readable = true) => ({ kind, readable });

describe("recommendations", () => {
  const web = env({
    bins: { nginx: "detected", docker: "detected", apache2: "not_detected", httpd: "not_detected", postgres: "not_detected", psql: "not_detected", pg_ctl: "not_detected", mysqld: "not_detected", mariadbd: "not_detected", mysql: "not_detected", mariadb: "not_detected", dockerd: "not_detected", nginx_: "not_detected" },
    paths: {
      "/etc/passwd": P("file"), "/etc/shadow": P("file", false), "/etc/group": P("file"), "/etc/gshadow": P("file", false),
      "/etc/ssh/sshd_config": P("file"), "/etc/ssh/sshd_config.d/": P("dir"), "/root/.ssh/authorized_keys": P("denied", false),
      "/etc/sudoers": P("file", false), "/etc/sudoers.d/": P("denied", false),
      "/etc/nginx/": P("dir"), "/etc/nginx/nginx.conf": P("file"), "/etc/nginx/conf.d/": P("dir"), "/etc/nginx/sites-available/": P("none", false), "/etc/nginx/sites-enabled/": P("none", false),
      "/etc/docker/": P("dir"), "/etc/docker/daemon.json": P("file"),
      "/etc/apache2/": P("none", false), "/etc/httpd/": P("none", false), "/etc/mysql/": P("none", false), "/etc/my.cnf": P("none", false),
      "/etc/postgresql/": P("none", false), "/var/lib/pgsql/": P("none", false), "/var/lib/postgresql/": P("none", false),
    },
  });
  const by = (recs, id) => recs.find((r) => r.templateId === id);

  it("proposes what the host shows, with the reason and the exact places, and invents nothing", () => {
    const recs = recommend(web, "recommended", []);
    expect(by(recs, "web-nginx").status).toBe("recommended");
    expect(by(recs, "web-nginx").paths.find((p) => p.path === "/etc/nginx/sites-available").state).toBe("missing");
    expect(by(recs, "web-nginx").watch.map((p) => p.path)).toEqual(["/etc/nginx/nginx.conf", "/etc/nginx/conf.d"]);
    expect(by(recs, "web-nginx").why.length).toBeGreaterThan(10);
    expect(by(recs, "container-docker").status).toBe("recommended");
  });
  it("calls a service that is not there not applicable, not 'not installed' and not recommended", () => {
    const recs = recommend(web, "recommended", []);
    for (const id of ["web-apache", "database-mysql", "database-postgresql"]) expect(by(recs, id).status).toBe("not_applicable");
  });
  it("says what needs permission: readable and unreadable are kept apart, and root is not assumed", () => {
    const recs = recommend(web, "recommended", []);
    const acc = by(recs, "linux-account-security");
    expect(acc.paths.filter((p) => p.state === "unreadable").map((p) => p.path)).toEqual(["/etc/shadow", "/etc/gshadow"]);
    expect(by(recs, "linux-admin-access").status).toBe("requires_permission");
    expect(summarize(recs).needPermission).toBeGreaterThan(0);
  });
  it("Essential includes three categories; Recommended includes the service ones that apply", () => {
    const inc = (p) => recommend(web, p, []).filter((r) => r.included).map((r) => r.category);
    expect(new Set(inc("essential"))).toEqual(new Set(["account", "ssh", "admin"]));
    expect(new Set(inc("recommended")).has("web")).toBe(true);
    expect(recommend(web, "advanced", [], undefined, ["ssh"]).filter((r) => r.included).map((r) => r.category)).toEqual(["ssh"]);
  });
  it("counts the review screen from the findings only", () => {
    const s = summarize(recommend(web, "essential", []));
    expect(s.categories).toBe(3);
    expect(s.detected).toBe(s.accessible + s.needPermission);
  });
  it("reports what protection already exists rather than offering it again", () => {
    expect(by(recommend(web, "recommended", [], (t) => (t === "web-nginx" ? "protected" : "none")), "web-nginx").status).toBe("already_protected");
    expect(by(recommend(web, "recommended", [], (t) => (t === "web-nginx" ? "partial" : "none")), "web-nginx").status).toBe("partially_protected");
  });
  it("is unsupported off Linux, and unable to verify when the host did not answer", () => {
    expect(recommend(env({ kernel: "freebsd", os: { status: "unsupported", id: "", version: "", pretty: "" } }), "recommended", []).every((r) => r.status === "not_applicable")).toBe(true);
    expect(by(recommend(env({ kernel: "" }), "recommended", []), "web-nginx").status).toBe("unable_to_verify");
  });
  it("a permission-denied folder is not 'not installed'", () => {
    expect(evidenceOf(env({ paths: { "/etc/nginx/": P("denied", false) }, bins: { nginx: "not_detected" } }), { bins: ["nginx"], paths: ["/etc/nginx/"] })).toBe("permission_denied");
    expect(evidenceOf(env({ paths: { "/etc/nginx/": P("none", false) }, bins: { nginx: "not_detected" } }), { bins: ["nginx"], paths: ["/etc/nginx/"] })).toBe("not_detected");
  });
  it("finds PostgreSQL's config where this host keeps it", () => {
    const e = env({ bins: { psql: "detected" }, found: { "database-postgresql#/etc/postgresql": ["/etc/postgresql/16/main/pg_hba.conf", "/etc/postgresql/16/main/postgresql.conf"] } });
    const r = by(recommend(e, "recommended", []), "database-postgresql");
    expect(r.watch.map((p) => p.path)).toEqual(["/etc/postgresql/16/main/pg_hba.conf", "/etc/postgresql/16/main/postgresql.conf"]);
  });
  it("a policy keeps its template id and version and starts nothing approved", () => {
    const rec = by(recommend(web, "recommended", []), "web-nginx");
    const p = policyFrom(rec, "h1", "srv", "pid", 5);
    expect([p.templateId, p.templateVersion, p.hostId, p.serverId, p.customized]).toEqual(["web-nginx", 1, "h1", "srv", false]);
  });
});

describe("coverage", () => {
  const pol = policy([path("/etc/ssh/sshd_config")]);
  const approved = { version: 1, capturedAt: 1, hostId: "h1", approvedAt: 1, entries: {}, gaps: {} };
  const ok = (at, extra = {}) => ({ at, hostId: "h1", status: "ok", note: "", inspected: 1, unavailable: 0, lastCompleteAt: at, ...extra });
  const NOW = 10_000_000;
  it("is protected only with an approved baseline and a recent complete scan", () => {
    expect(policyCoverage(pol, undefined, undefined, NOW).status).toBe("not_enabled");
    expect(policyCoverage(pol, { approved: null, candidate: approved, history: [] }, undefined, NOW).detail).toMatch(/waiting/);
    expect(policyCoverage(pol, { approved, candidate: null, history: [] }, undefined, NOW).status).toBe("unknown");
    expect(policyCoverage(pol, { approved, candidate: null, history: [] }, ok(NOW - 1000), NOW).status).toBe("protected");
    expect(policyCoverage(pol, { approved, candidate: null, history: [] }, ok(NOW - 3_000_000), NOW).status).toBe("unknown");
    expect(policyCoverage(pol, { approved, candidate: null, history: [] }, ok(NOW - 1000, { status: "failed", note: "timed out" }), NOW).status).toBe("unknown");
  });
  it("is partial when some paths could not be read, and requires permission when none could", () => {
    const set = { approved, candidate: null, history: [] };
    expect(policyCoverage(pol, set, ok(NOW - 1, { status: "partial", unavailable: 1, inspected: 3, note: "one path could not be read" }), NOW).status).toBe("partial");
    expect(policyCoverage(pol, set, ok(NOW - 1, { status: "partial", unavailable: 2, inspected: 0 }), NOW).status).toBe("requires_permission");
    expect(policyCoverage(pol, { approved: { ...approved, gaps: { "/x": "denied" } }, candidate: null, history: [] }, ok(NOW - 1), NOW).status).toBe("partial");
  });
  it("weighs a category by its weakest policy, and says not applicable only from evidence", () => {
    const st = emptyState();
    st.envs.h1 = env({ bins: { nginx: "not_detected", apache2: "not_detected", httpd: "not_detected" }, paths: { "/etc/nginx/": P("none", false), "/etc/apache2/": P("none", false), "/etc/httpd/": P("none", false) } });
    expect(categoryCoverage(st, "h1", NOW).find((c) => c.category === "web").status).toBe("not_applicable");
    expect(categoryCoverage(st, "h1", NOW).find((c) => c.category === "ssh").status).toBe("not_enabled");
    expect(categoryCoverage(emptyState(), "other", NOW).every((c) => c.status === "unknown")).toBe(true);
    st.policies = [pol];
    st.baselines.p1 = { approved, candidate: null, history: [] };
    st.scans.p1 = ok(NOW - 1);
    expect(categoryCoverage(st, "h1", NOW).find((c) => c.category === "ssh").status).toBe("protected");
    expect(isFresh(ok(NOW - 1), 300, NOW)).toBe(true);
  });
  it("scopes coverage to the connection that scans: another profile of the server is not credited", () => {
    const st = emptyState();
    st.policies = [pol];
    st.baselines.p1 = { approved, candidate: null, history: [] };
    st.scans.p1 = ok(NOW - 1);
    expect(categoryCoverage(st, "h1", NOW).find((c) => c.category === "ssh").status).toBe("protected");
    expect(categoryCoverage(st, "h-other-profile", NOW).find((c) => c.category === "ssh").status).toBe("unknown");
  });
});

import { approveCandidate, captureCandidate, discardCandidate, due, ingestScan, pathStatuses, removePolicy, upsertPolicy } from "../fim/engine";
import { probeHost, scanPolicy } from "../fim/runner";

/** A "host" that is this computer's shell: the same scripts, run for real. */
const local = (calls = []) => ({
  open: async (h) => (calls.push(["open", h]), `s-${h}`),
  exec: async (s, script) => (calls.push(["exec", s]), { stdout: sh(script), stderr: "", code: 0 }),
  close: async (s) => void calls.push(["close", s]),
});

describe("the workflow through the page's state", () => {
  it("probe, recommend, baseline candidate, approve, change, scan, no duplicates, history kept", async () => {
    const dir = mkdtempSync(join(tmpdir(), "fim-"));
    const file1 = join(dir, "sshd_config");
    writeFileSync(file1, "A\n");
    chmodSync(file1, 0o600);
    const calls = [];
    const r = local(calls);

    // detect the environment of the host, and read nothing else
    const probed = await probeHost(r, "h1", 100);
    expect(probed.env.kernel).toBe("linux");
    expect(calls.map((c) => c[0])).toEqual(["open", "exec", "close"]);

    let st = emptyState();
    let n = 0;
    const id = () => `e${++n}`;
    const pol = policy([path(file1)]);
    st = upsertPolicy(st, pol);

    // an initial scan is only a candidate: nothing is compared, nothing is "protected"
    const first = await scanPolicy(r, pol);
    expect(first.ok).toBe(true);
    st = captureCandidate(st, "p1", first.out, "h1", 1000);
    expect(st.baselines.p1.approved).toBeNull();
    expect(st.baselines.p1.candidate.version).toBe(1);
    expect(ingestScan(st, pol, first, 1500, id).summary.status).toBe("failed");
    expect(categoryCoverage(st, "h1", 2000).find((c) => c.category === "ssh").status).toBe("not_enabled");

    st = approveCandidate(st, "p1", 2000);
    expect(st.baselines.p1.approved.approvedAt).toBe(2000);
    expect(due(st, 2000 + 301_000, new Set()).map((p) => p.id)).toEqual(["p1"]);
    expect(due(st, 2000 + 10_000, new Set())).toEqual([]);

    const scan = async (now) => {
      const res = ingestScan(st, pol, await scanPolicy(r, pol), now, id);
      st = res.state;
      return res;
    };
    // unchanged: protected, nothing announced
    let res = await scan(3000);
    expect(res.created).toEqual([]);
    expect(res.summary.status).toBe("ok");
    expect(categoryCoverage(st, "h1", 3000).find((c) => c.category === "ssh").status).toBe("protected");

    // modify → one event, with the window it was detected in
    writeFileSync(file1, "B\n");
    res = await scan(4000);
    expect(res.created.length).toBe(1);
    expect(res.created[0].lastUnchangedAt).toBe(3000);
    expect(res.created[0].firstDetectedAt).toBe(4000);
    expect(pathStatuses(st, pol)[file1]).toBe("changed");
    // the same state: no second alert
    res = await scan(5000);
    expect(res.created.length).toBe(0);
    expect(st.events.length).toBe(1);
    // permissions → a second, distinct event
    chmodSync(file1, 0o644);
    res = await scan(6000);
    expect(res.created.length).toBe(1);
    // delete → third; restore → baseline no longer differs
    rmSync(file1);
    res = await scan(7000);
    expect(res.created[0].kinds).toEqual(["deleted"]);
    writeFileSync(file1, "A\n");
    chmodSync(file1, 0o600);
    res = await scan(8000);
    expect(pathStatuses(st, pol)[file1]).toBe("changed"); // earlier events stay open until a person deals with them
    expect(st.events.length).toBe(3);

    // approving a new baseline keeps the old one and every event
    writeFileSync(file1, "C\n");
    st = captureCandidate(st, "p1", (await scanPolicy(r, pol)).out, "h1", 9000);
    expect(st.baselines.p1.candidate.version).toBe(2);
    st = approveCandidate(st, "p1", 9500);
    expect(st.baselines.p1.approved.version).toBe(2);
    expect(st.baselines.p1.history.map((b) => b.version)).toEqual([1]);
    expect(st.events.length).toBe(3);
    res = await scan(10_000);
    expect(res.created).toEqual([]);

    // discarding a candidate leaves the approved one alone; removing a policy keeps its events
    st = captureCandidate(st, "p1", (await scanPolicy(r, pol)).out, "h1", 11_000);
    st = discardCandidate(st, "p1");
    expect(st.baselines.p1.candidate).toBeNull();
    expect(st.baselines.p1.approved.version).toBe(2);
    st = removePolicy(st, "p1");
    expect(st.policies).toEqual([]);
    expect(st.events.length).toBe(3);
    rmSync(dir, { recursive: true });
  });

  it("scans with the connection the policy names, and nothing else", async () => {
    const calls = [];
    const pol = policy([path("/tmp/none-" + Date.now())], { hostId: "profile-ali" });
    await scanPolicy(local(calls), pol);
    expect(calls.filter((c) => c[0] === "open")).toEqual([["open", "profile-ali"]]);
  });

  it("a failed connection, a timeout or a cancelled scan records a failure and changes nothing else", async () => {
    let st = emptyState();
    const pol = policy([path("/tmp/x")]);
    st = upsertPolicy(st, pol);
    const approvedBase = { version: 1, capturedAt: 1, hostId: "h1", approvedAt: 1, entries: { "/tmp/x": file("/tmp/x", "aa") }, gaps: {} };
    st = { ...st, baselines: { p1: { approved: approvedBase, candidate: null, history: [] } } };
    const down = { open: async () => { throw "connection refused"; }, exec: async () => ({}), close: async () => {} };
    const r1 = ingestScan(st, pol, await scanPolicy(down, pol), 5, () => "e");
    expect(r1.summary).toMatchObject({ status: "failed", note: "connection refused" });
    expect(r1.state.events).toEqual([]);
    const slow = { open: async () => "s", exec: async () => { throw new Error("timed out after 60s"); }, close: async () => {} };
    expect(ingestScan(st, pol, await scanPolicy(slow, pol), 5, () => "e").summary.note).toMatch(/timed out/);
    const ctl = new AbortController();
    ctl.abort();
    const cancelled = await scanPolicy(local(), pol, ctl.signal);
    expect(cancelled).toEqual({ ok: false, error: "cancelled" });
    // a failed scan is not healthy: coverage is unknown, and the last good scan time is kept for the next one
    st = r1.state;
    expect(categoryCoverage(st, "h1", 6).find((c) => c.category === "ssh").status).toBe("unknown");
  });

  it("a probe whose answer was cut off recommends nothing", async () => {
    const cut = { open: async () => "s", exec: async () => ({ stdout: "KERNEL\tLinux\n", stderr: "", code: 0 }), close: async () => {} };
    expect(await probeHost(cut, "h1", 1)).toHaveProperty("error");
  });

  it("a restart finds overdue policies and loses no baseline or event", () => {
    const st = emptyState();
    st.policies = [policy([path("/x")]), { ...policy([path("/y")]), id: "p2", enabled: false }, { ...policy([path("/z")]), id: "p3" }];
    const base = { version: 1, capturedAt: 1, hostId: "h1", approvedAt: 1, entries: {}, gaps: {} };
    st.baselines = { p1: { approved: base, candidate: null, history: [] }, p2: { approved: base, candidate: null, history: [] } };
    st.scans = { p1: { at: 0, hostId: "h1", status: "ok", note: "", inspected: 1, unavailable: 0, lastCompleteAt: 0 } };
    const reloaded = JSON.parse(JSON.stringify(st));
    expect(due(reloaded, 10 ** 9, new Set()).map((p) => p.id)).toEqual(["p1"]); // p2 is paused, p3 has no baseline
    expect(due(reloaded, 10 ** 9, new Set(["p1"]))).toEqual([]); // never two scans of one policy at once
  });
});

import { alertSeverity, fimAlert } from "../fim/alerting";
import { addAlert } from "../ops/alerts";

describe("alerts go through the existing list", () => {
  const ev = { id: "e1", policyId: "p1", hostId: "h1", path: "/etc/shadow", kinds: ["content", "permissions"], severity: "critical", before: null, after: null, fingerprint: "fp", firstDetectedAt: 5000, lastSeenAt: 5000, lastUnchangedAt: 4000, seen: 1, state: "open", ackAt: null, resolvedAt: null };
  it("says what changed and the window, never who or when exactly", () => {
    const a = fimAlert(ev, "account", "production-01", 1);
    expect(a.kind).toBe("fim");
    expect(a.severity).toBe("critical");
    expect(a.message).toMatch(/Sensitive account file changed: \/etc\/shadow/);
    expect(a.message).toMatch(/content changed, permissions changed/);
    expect(a.message).toMatch(/Who changed it is not known/);
    expect(a.message).toMatch(/matched the baseline at/);
  });
  it("the same state is one alert that counts up; a different one is a new alert", () => {
    const a = fimAlert(ev, "account", "h", 1);
    const once = addAlert([], a, 100);
    expect(addAlert(once.list, { ...a, id: 2, at: 6000 }, 100).merged).toBe(true);
    expect(addAlert(once.list, fimAlert({ ...ev, fingerprint: "other" }, "account", "h", 3), 100).merged).toBe(false);
  });
  it("keeps four levels on the event and two in the shared list", () => {
    expect(["critical", "high", "medium", "low"].map(alertSeverity)).toEqual(["critical", "warning", "warning", "warning"]);
  });
});

import { channelAdapter } from "../fim/channels";
import { Notifier } from "../ops/notify";

describe("alerts on Telegram, Bale and email", () => {
  const alert = (kind = "fim", severity = "critical") => ({ id: 1, at: 1, hostId: "h", host: "web-01", kind, severity, message: "File changed: /etc/passwd", quiet: false, ack: null });
  it("sends a changed file on the switched-on channels and only that kind of alert", async () => {
    const sent = [];
    const n = new Notifier();
    n.add(channelAdapter(async (a) => (sent.push(a), [{ channel: "telegram", error: null }]), () => {}));
    await n.send(alert());
    await n.send(alert("cpu", "warning"));
    expect(sent).toEqual([{ target: "web-01", rule: "File Integrity", summary: "File changed: /etc/passwd", critical: true }]);
  });
  it("says so when a channel fails, and says nothing when none is switched on", async () => {
    const said = [];
    const n = new Notifier();
    n.add(channelAdapter(async () => [{ channel: "bale", error: "chat not found" }], (m) => said.push(m)));
    await n.send(alert("fim", "warning"));
    expect(said[0]).toMatch(/bale: chat not found/);
    const quiet = [];
    const n2 = new Notifier();
    n2.add(channelAdapter(async () => [], (m) => quiet.push(m)));
    await n2.send(alert());
    expect(quiet).toEqual([]);
  });
  it("honours quiet hours like every other alert", async () => {
    const sent = [];
    const n = new Notifier();
    n.add(channelAdapter(async (a) => (sent.push(a), []), () => {}));
    await n.send({ ...alert(), quiet: true });
    expect(sent).toEqual([]);
  });
});
