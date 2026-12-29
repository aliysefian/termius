# Implementation plan and status

| Phase | Deliverable | Status |
|---|---|---|
| 0 | Audit | Done |
| 1 | Typed contracts and boundaries | Done |
| 2 | Collectors | Partial: host figures, Docker and Podman and systemd counts. No TLS, database, backup, Kubernetes |
| 3 | Privacy and policy gateway | Done for chat requests |
| 4 | IPC and isolation | Partial: command guards, crate boundaries, sandboxed MCP adapter on Linux. No OS isolation for provider requests |
| 5 | Snapshots and rules | Done: encrypted history and growth rule |
| 6 | Dashboard | Partial: overview list |
| 7 | Topology | Partial: health, filter and dependents on the existing map; jump-host links only for MCP |
| 8 | Provider abstraction and settings | Done, inside the Intelligence page |
| 9 | OpenAI-compatible and Sub2API | Done; tried with a real llama.cpp server, not with a Sub2API instance |
| 10 | Native and local adapters | Anthropic format tried with a real llama.cpp server, Gemini against mocks; both checked against the official SDKs; Azure not started |
| 11 | Assistant | Partial: single questions, no tool calls |
| 12 | Data Sharing Inspector | Done |
| 13 | MCP | Read-only, Linux; tested with a stand-in client only. Held back from releases by the `mcp-preview` cargo feature |
| 14 | Time Machine | Partial: timeline and two-point comparison |
| 15 | Usage and audit | Partial: tokens and requests; no cost estimates or monthly budget |
| 16 | Hardening and release validation | Partial: the owner chose to release AI as experimental and off by default in 0.69.0; no independent review yet |

## Next, in order
1. Try Sub2API and the commercial providers with real keys (`crates/intel/tests/live.rs` runs against any of them).
2. Independent security review.
3. A real MCP client, in a build made with `pnpm tauri dev --features mcp-preview`. Then remove the gate (`MCP_AVAILABLE` in `src-tauri/src/intelligence.rs`) and bring back its guide and tutorial from `045dcf9`.
4. TLS, database and backup collectors.
