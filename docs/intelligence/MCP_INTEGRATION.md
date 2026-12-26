# MCP

> **Not in released versions.** AI and MCP are held back until they have been tried against real providers and clients and independently reviewed. They exist only in builds made with `--features ai-preview`; elsewhere the switches are absent and the commands refuse.

SSHVault can let an MCP client on the same computer **read** health facts you approve. **Linux only, kernel 6.7 or newer. Experimental: not yet tried with a real MCP client.**

## Set up
1. Under **Insights → Privacy**, switch on **Enable AI** and **Enable external AI** (what a client reads normally goes on to its provider).
2. Under **Insights → MCP**, tick **Allow MCP clients**.
3. Copy the configuration shown there into your client. It looks like this and holds no secret:
```json
{ "mcpServers": { "sshvault": { "command": "/path/to/sshvault", "args": ["mcp"] } } }
```
4. Start the client. Its request appears on the MCP tab. Choose what it may read, which hosts, and for how long, then **Approve** or **Deny**. Until then every tool answers "waiting for approval".
5. **Revoke** at any time. Locking the vault, quitting, or switching AI, external AI or MCP off ends every session.

The client sees what was last checked. It cannot start a check: use **Check** or background checks on the Overview.

## How it works
```
MCP client ─stdio─ sshvault mcp (sandboxed, copies lines) ─unix socket─ app (parses, authorises, answers)
```
- The socket is mode 0600 in your runtime folder, checks the caller's user id, and exists only while MCP is on and the vault is unlocked. There is no network listener.
- Protocol `2025-11-25` (also `2025-06-18`, `2025-03-26`): `initialize`, `ping`, `tools/list`, `tools/call`. Newer protocol revisions, resources, prompts and HTTP transport are not implemented.
- Limits: 8 sessions, 20 new connections and 30 calls per session a minute, 64 KiB per request, 256 KiB per result, approval at most 24 hours.
- The audit log records requests, approvals, revocations and each call by tool name.

## What this does not protect
- **SSHVault cannot limit what your AI program does.** It controls only what it hands out. A program running as you can use your files, run `ssh`, or use SSHVault's command-line access if you switched that on. Restrict it in its own settings or run it in its own sandbox.
- The client's name is what it calls itself. The program name shown beside it comes from the operating system and is a hint, not proof.
- Any program of your user can connect to the socket without the adapter. Approval is what stands between it and data.
