# Threat model

| Threat | Mitigation | Remaining risk |
|---|---|---|
| Prompt injection from server data | No server string enters the context | A typed question can carry injected text; the model still has no tools |
| Credential exfiltration | No path from AI code to credentials (dependency graph) | Same process memory |
| Malicious provider reply | Rendered as plain text; size capped; no links, images or actions | The text itself can mislead; verify before acting |
| Tool abuse, tool loops | MCP tools are read-only over cached data; 30 calls a minute | A client can poll what it was granted until revoked |
| Unapproved or lookalike MCP client | Every session needs approval; nothing pre-ticked; OS program name shown | The client name is self-declared; a person can approve the wrong one |
| Compromised MCP adapter | Landlock and seccomp; holds no data | Kernel flaws; the client itself is not confined |
| Audit flooding by a client | Calls and connections rate limited before approval too | Sustained reconnecting still adds entries slowly |
| Unauthorised enumeration | Only hosts the user selected and collected are included | Window code chooses the list |
| Provider key leakage | Keychain; sensitive header; never serialised to the window; echo withheld | Header copies in memory are not zeroised |
| Malicious redirect | Redirects disabled | |
| SSRF | Destination set only by the user; https, or http to loopback; link-local refused | A user can point at any https address; DNS is not pinned |
| Unsafe IPC | Main window only, vault unlocked | A compromised main window |
| Cross-session leakage | References and readings cleared on lock; no conversation history is sent | |
| Denial of service | Size limits, timeouts, one request at a time, rate limit | A slow provider holds the single slot until timeout or cancel |
| Sensitive logging | Audit holds codes and counts only | Model ids are user-entered and recorded |
| Tampering with local files | Damaged settings fall back to AI off | Settings and audit are not authenticated; a local attacker can enable AI or MCP or edit the audit log |
