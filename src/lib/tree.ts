import { serverGroups } from "./servers";
import type { Host, Uuid, VaultRecord } from "./types";

export interface GroupNode {
  name: string;
  path: string;
  children: GroupNode[];
  hosts: VaultRecord<Host>[];
  /** Set when this node is a server (several saved connections to one machine), not a folder. Its path is `srv:<id>`. */
  server?: { id: Uuid; defaultId: Uuid | null };
}

/** The tree path of a server's node; no folder path can collide with it, since a folder name never contains a colon-prefixed key. */
export const serverPath = (id: Uuid) => `srv:${id}`;

export type HostSort = "name" | "hostname" | "updated" | "lastused";
export type HostComparator = (a: VaultRecord<Host>, b: VaultRecord<Host>) => number;

const comparators: Record<HostSort, HostComparator> = {
  name: (a, b) => (a.data?.label ?? "").localeCompare(b.data?.label ?? ""),
  hostname: (a, b) => (a.data?.hostname ?? "").localeCompare(b.data?.hostname ?? ""),
  updated: (a, b) => b.updated_at - a.updated_at,
  // Needs per-computer usage data; callers pass a comparator for this one.
  lastused: (a, b) => (a.data?.label ?? "").localeCompare(b.data?.label ?? ""),
};

/** Every group path in the tree, including nested ones. */
export function groupPaths(node: GroupNode): string[] {
  return node.children.flatMap((c) => [c.path, ...groupPaths(c)]);
}

/** One row of a flattened tree, in the same order the tree renders them. */
export type TreeRow =
  | { kind: "group"; key: string; path: string; name: string; depth: number; parentKey: string | null }
  | { kind: "host"; key: string; id: string; depth: number; parentKey: string | null };

/**
 * Flattens a tree into the order it's drawn in, respecting which groups are
 * collapsed, so arrow-key navigation can move through exactly what's on
 * screen. Each child group (with its subtree, if expanded) comes before
 * this node's own hosts, matching HostTreeNode's render order.
 */
export function flattenTree(node: GroupNode, collapsed: ReadonlySet<string>, depth = 0, parentKey: string | null = null): TreeRow[] {
  const rows: TreeRow[] = [];
  for (const child of node.children) {
    const key = `g:${child.path}`;
    rows.push({ kind: "group", key, path: child.path, name: child.name, depth, parentKey });
    if (!collapsed.has(child.path)) rows.push(...flattenTree(child, collapsed, depth + 1, key));
  }
  for (const host of node.hosts) {
    rows.push({ kind: "host", key: `h:${host.id}`, id: host.id, depth, parentKey });
  }
  return rows;
}

/** Fold a flat host list into a tree keyed by each host's slash-separated group path. */
export function buildTree(hosts: VaultRecord<Host>[], sortBy: HostSort | HostComparator = "name", all: VaultRecord<Host>[] = hosts): GroupNode {
  const root: GroupNode = { name: "", path: "", children: [], hosts: [] };
  // A server with two or more of the hosts shown is one node, placed in the folder of its first member; the members
  // keep their own `group` and are still ordinary hosts. A server with one host shown is just that host. `all` is
  // every host, so the server's name does not change while a search hides some of its members.
  const named = serverGroups(all);
  const shown = serverGroups(hosts);
  const asServer = new Map<Uuid, GroupNode>();
  for (const g of shown.values()) {
    if (g.members.length < 2) continue;
    asServer.set(g.id, { name: named.get(g.id)?.name ?? g.name, path: serverPath(g.id), children: [], hosts: g.members, server: { id: g.id, defaultId: named.get(g.id)?.defaultId ?? g.defaultId } });
  }
  for (const h of hosts) {
    if (!h.data) continue;
    const srv = h.data.server ? asServer.get(h.data.server.id) : undefined;
    // The anchor is the server's first member: the node sits where that connection was filed, and the others
    // add nothing of their own to the tree (not even the empty folders their own `group` would make).
    if (srv && srv.hosts[0].id !== h.id) continue;
    const parts = h.data.group.split("/").map((p) => p.trim()).filter(Boolean);
    let node = root;
    let path = "";
    for (const part of parts) {
      path = path ? `${path}/${part}` : part;
      let child = node.children.find((c) => c.name === part);
      if (!child) {
        child = { name: part, path, children: [], hosts: [] };
        node.children.push(child);
      }
      node = child;
    }
    if (srv) node.children.push(srv);
    else node.hosts.push(h);
  }
  const sort = (n: GroupNode) => {
    n.children.sort((a, b) => a.name.localeCompare(b.name));
    if (!n.server) n.hosts.sort(typeof sortBy === "function" ? sortBy : comparators[sortBy]);
    n.children.forEach(sort);
  };
  sort(root);
  return root;
}
