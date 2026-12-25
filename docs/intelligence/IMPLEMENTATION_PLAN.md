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
| 9 | OpenAI-compatible and Sub2API | Done against mocks |
| 10 | Native and local adapters | Anthropic and Gemini against mocks; local via OpenAI mode; Azure not started |
| 11 | Assistant | Partial: single questions, no tool calls |
| 12 | Data Sharing Inspector | Done |
| 13 | MCP | Read-only, Linux; tested with a stand-in client only |
| 14 | Time Machine | Partial: timeline and two-point comparison |
| 15 | Usage and audit | Partial: tokens and requests; no cost estimates or monthly budget |
| 16 | Hardening and release validation | Not done |

## Next, in order
1. Try real providers (Sub2API first), a real keychain and a real MCP client; build on Windows and macOS.
2. Independent security review before releasing the AI and MCP switches.
3. TLS, database and backup collectors.
