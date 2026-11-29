// What an account under a server is called and how it logs in, for display. The login is the saved credential's:
// the username and the kind of authentication are read from it, never any secret.
import type { Host, Identity } from "./types";

export type AuthKind = "password" | "key" | "agent" | "ask";

export const AUTH_LABEL: Record<AuthKind, string> = { password: "Password", key: "SSH key", agent: "SSH agent", ask: "Asks when connecting" };

export function authKind(identity: Identity | undefined): AuthKind {
  switch (identity?.auth.type) {
    case "password":
      return "password";
    case "private_key":
    case "key":
    case "key_file":
      return "key";
    case "agent":
      return "agent";
    default:
      return "ask";
  }
}

/** The account's name in a list: the login name when there is one, else the connection's own label. */
export function accountName(host: Host, identity: Identity | undefined): string {
  return identity?.username?.trim() || host.label;
}

/** An account's one-line description for a tooltip or a screen reader: who, how, where. Never a secret. */
export function accountSummary(host: Host, identity: Identity | undefined): string {
  const where = `${host.hostname}${host.port !== 22 ? `:${host.port}` : ""}`;
  return `${accountName(host, identity)} · ${AUTH_LABEL[authKind(identity)]} · ${where}`;
}
