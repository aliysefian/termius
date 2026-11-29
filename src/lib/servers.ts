// Servers: several saved connections to one machine, shown together. A connection joins a server only when the person
// says so (never because the address or the name looks alike), keeps its own id, login, port, jump host and proxy, and
// stays a host of its own: a server is just `Host.server` carrying the same id on each member. So there is no record
// to migrate, nothing that can be orphaned, and ungrouping only removes that one field.
import type { Host, Uuid, VaultRecord } from "./types";

export type HostRecord = VaultRecord<Host>;

export interface ServerGroup {
  id: Uuid;
  name: string;
  /** The default connection first, then by label. Only live hosts. */
  members: HostRecord[];
  /** The member a plain Connect uses, or null when none is marked (then the person picks the account). */
  defaultId: Uuid | null;
}

const live = (h: HostRecord): h is HostRecord & { data: Host } => !!h.data && !h.deleted;
const byId = (a: HostRecord, b: HostRecord) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);

/**
 * The servers that exist among the hosts. Members written by different devices can disagree about the name or the
 * default (each is its own record), so both are settled by a fixed rule: the default is the marked member with the
 * lowest id, and the name is the default's, or else the lowest-id member's. The same hosts always give the same answer.
 */
export function serverGroups(hosts: HostRecord[]): Map<Uuid, ServerGroup> {
  const by = new Map<Uuid, HostRecord[]>();
  for (const h of [...hosts].filter(live).sort(byId)) {
    const link = h.data.server;
    if (link?.id) by.set(link.id, [...(by.get(link.id) ?? []), h]);
  }
  const out = new Map<Uuid, ServerGroup>();
  for (const [id, list] of by) {
    const dflt = list.find((h) => h.data?.server?.default) ?? null;
    const named = dflt ?? list[0];
    const members = [...list].sort((a, b) => Number(b.id === dflt?.id) - Number(a.id === dflt?.id) || (a.data?.label ?? "").localeCompare(b.data?.label ?? "") || byId(a, b));
    out.set(id, { id, name: named.data?.server?.name || named.data?.label || "Server", members, defaultId: dflt?.id ?? null });
  }
  return out;
}

/** A change to one host: save `data` as that host. Nothing else about a host is ever part of a grouping change. */
export interface Patch {
  id: Uuid;
  data: Host;
}

const withServer = (h: HostRecord, server: Host["server"]): Patch => {
  const { server: _drop, ...rest } = h.data as Host;
  return { id: h.id, data: server ? { ...rest, server } : (rest as Host) };
};

/** Put these hosts under one server. With `serverId` they join that one (their name follows it); without, a new one starts. */
export function groupPatches(hosts: HostRecord[], ids: Uuid[], name: string, serverId?: Uuid, newId: () => Uuid = () => crypto.randomUUID()): Patch[] {
  const id = serverId ?? newId();
  const picked = new Set(ids);
  const clean = name.trim();
  return hosts
    .filter((h) => live(h) && picked.has(h.id))
    .map((h) => withServer(h, { id, name: clean, ...(h.data?.server?.id === id && h.data.server.default ? { default: true } : {}) }));
}

/** Take one connection out of its server. The connection itself is untouched. */
export function ungroupPatch(host: HostRecord): Patch[] {
  return live(host) && host.data.server ? [withServer(host, undefined)] : [];
}

/** Break the whole server up: every member becomes an ordinary host again. */
export function dissolvePatches(group: ServerGroup): Patch[] {
  return group.members.flatMap(ungroupPatch);
}

export function renamePatches(group: ServerGroup, name: string): Patch[] {
  const clean = name.trim();
  if (!clean) return [];
  return group.members.filter((m) => m.data?.server?.name !== clean).map((m) => withServer(m, { ...m.data!.server!, name: clean }));
}

/** Make one member the default; every other member stops being it, so there is exactly one. `null` leaves none. */
export function defaultPatches(group: ServerGroup, hostId: Uuid | null): Patch[] {
  return group.members
    .filter((m) => !!m.data?.server?.default !== (m.id === hostId))
    .map((m) => {
      const { default: _d, ...link } = m.data!.server!;
      return withServer(m, m.id === hostId ? { ...link, default: true } : link);
    });
}

/**
 * Which connection a plain "Connect" on a server uses: the marked default, and only that. When none is marked, or
 * the marked one is gone, the answer is null and the person chooses; it never falls back to an account on its own
 * (least of all a more privileged one).
 */
export function connectTarget(group: ServerGroup): Uuid | null {
  return group.defaultId && group.members.some((m) => m.id === group.defaultId) ? group.defaultId : null;
}

/**
 * Connections that might be the same machine: ungrouped SSH hosts with the same address. Only a suggestion, since an
 * address does not prove it (two ports can be two machines, a proxy can front many); applying it is the person's choice.
 */
export function suggestions(hosts: HostRecord[], dismissed: ReadonlySet<string> = new Set()): { key: string; hostname: string; ids: Uuid[] }[] {
  const by = new Map<string, HostRecord[]>();
  for (const h of hosts) {
    if (!live(h) || h.data.server || (h.data.protocol && h.data.protocol !== "ssh")) continue;
    const k = h.data.hostname.trim().toLowerCase();
    if (k) by.set(k, [...(by.get(k) ?? []), h]);
  }
  return [...by]
    .filter(([, l]) => l.length >= 2)
    .map(([hostname, l]) => ({ key: `${hostname}:${l.map((h) => h.id).sort().join(",")}`, hostname, ids: l.sort(byId).map((h) => h.id) }))
    .filter((s) => !dismissed.has(s.key))
    .sort((a, b) => a.hostname.localeCompare(b.hostname));
}
