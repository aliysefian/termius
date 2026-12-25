# Repository audit

Audit of SSHVault 0.68.0 (commit `5c0de1b`) before the intelligence work. It covers the parts that matter for this feature; it is not a line-by-line review of the whole application. See also `docs/engineering/SECURITY_AUDIT.md` and `docs/vault-architecture.md`.

## Shape
- One Rust package (`src-tauri`, about 100 modules) as a Tauri 2 app, with patched crates under `vendor/`. No workspace before this work.
- SvelteKit and Svelte 5 frontend; typed IPC wrappers in `src/lib/api.ts`; state in `src/lib/stores`.
- State lives in `AppState` (`commands.rs`). The vault is encrypted files; some local stores (FIM, config history, runbook history) sit in the app config folder.
- CI: tests, clippy and type check on Linux, Windows and macOS (`.github/workflows/build.yml`); dependency audit.

## Reused
| Need | Existing component |
|---|---|
| Host readings | `hostmetrics` engine: one fixed read-only script, shared samples, bounded concurrency, back-off |
| Login to hosts | `commands::alerting::AlertHost`, through that engine |
| Lock handling | `close_everything` in `commands.rs` |
| Keychain library | `keyring`, under a new service name |
| HTTP/TLS | `reqwest` with rustls and ring, already built |
| Secret redaction for display | `mask.rs`, `httpredact.rs` (not used as an AI control: redaction is not a boundary) |

Exists but not yet used by intelligence: containers, Kubernetes, opslogs, monitoring engine checks and alerts, network diagnostics, the infrastructure explorer and topology views.

## Paths that carry secrets or raw data
| Path | What it carries | Note |
|---|---|---|
| `reveal_identity`, `export_private_key` | Passwords, private keys | Master-password gated |
| SSH, SFTP, database, container commands | Raw output and data to the webview | By design; none of it reaches the intelligence crate |
| `sessionlog.rs` | Terminal output to a plain file | Only when the user records |
| `control.rs` (CLI socket) | Host list; `run` executes commands | Off by default; `run` needs approval, which can be remembered for a period |
| `agent.rs` | SSH signatures with vault keys | Off by default, per-key approval |
| `crashlog.rs` | Panic location, truncated message | Truncated before formatted values |
| Monitoring notifications | Alert text to Telegram and similar | User-configured external destination |

**Relevant to AI agents on the same computer:** the CLI socket and the SSH agent are open to any process of the same user while enabled. This predates the intelligence work and no in-app control can isolate an outside agent from them.

## Missing before this work
AI provider support, a typed safe-data contract, a privacy gateway, health rules over host readings, a local AI audit trail. Still missing: see `IMPLEMENTATION_PLAN.md`.

## Constraints
- The app is one process; there is no existing sandboxing to build on.
- Readings are Linux-only (`hostmetrics` has no adapter for other systems).
- Linux keychain needs a Secret Service; without one, a provider that needs a key cannot be used.
