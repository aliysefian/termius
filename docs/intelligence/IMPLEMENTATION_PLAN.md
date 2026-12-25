# Implementation plan and status

| Phase | Deliverable | Status |
|---|---|---|
| 0 | Audit | Done |
| 1 | Typed contracts and boundaries | Done |
| 2 | Collectors | Partial: host availability, CPU, memory, swap, disk use, load, temperature. No Docker, Podman, systemd, TLS, database, backup, Kubernetes |
| 3 | Privacy and policy gateway | Done for chat requests |
| 4 | IPC and isolation | Partial: command guards and crate boundary; no OS isolation |
| 5 | Snapshots and rules | Partial: rules; latest reading in memory only, no history |
| 6 | Dashboard | Partial: overview list |
| 7 | Topology | Not started |
| 8 | Provider abstraction and settings | Done, inside the Intelligence page |
| 9 | OpenAI-compatible and Sub2API | Done against mocks |
| 10 | Native and local adapters | Anthropic and Gemini against mocks; local via OpenAI mode; Azure not started |
| 11 | Assistant | Partial: single questions, no tool calls |
| 12 | Data Sharing Inspector | Done |
| 13 | MCP | Not started |
| 14 | Time Machine | Not started |
| 15 | Usage and audit | Partial: tokens and requests; no cost estimates or monthly budget |
| 16 | Hardening and release validation | Not done |

## Next, in order
1. Try real providers (Sub2API first) and a real keychain; build on Windows and macOS.
2. Independent security review before releasing the AI switch.
3. Snapshot history, then rules that need it (disk growth, restarts).
4. Service and container collectors with fixed commands and numeric output.
5. Topology from verified relationships only.
6. An OS-isolated adapter process; only then tools and MCP.
