# Security testing

Run `cargo test` and `cargo clippy --all-targets -- -D warnings` in `src-tauri`, and `pnpm check && pnpm test`.

| Scenario from the brief | Covered by |
|---|---|
| Identities, key, figures in outgoing data | `what_is_shown_is_what_is_sent_and_holds_no_identity_figure_or_key`, `a_real_reading_leaves_no_trace_of_this_machine_in_the_request` |
| Unknown or free-text fields | `the_context_has_only_known_words_numbers_and_references` |
| Secrets typed by the user | `screen` tests, `free_text_limits_and_budget` |
| AI disabled, no requests | `switched_off_means_nothing_is_contacted` |
| Redirect, error body, oversized and HTML replies | `redirects_are_not_followed_and_error_bodies_are_not_passed_on`, `models_are_discovered_and_bad_responses_are_refused` |
| Key echoed by provider | `a_reply_that_echoes_the_key_is_withheld_even_when_split_over_events` |
| Cancel and revoke | `revoking_cancels_the_request_in_flight` |
| Dependency boundary | `tests/isolation.rs` |
| MCP: approval, permissions, scope, expiry, revocation, limits, bad input | `crates/intel/tests/mcp.rs` |
| MCP socket permissions, long lines, shutdown | `intel_mcp.rs` tests |
| Adapter sandbox denials, and the built program end to end | `crates/mcp/tests/sandbox.rs`, `tests/mcp_adapter.rs` (skip on kernels older than 6.7) |
| Markup in replies stays text | Manual headless browser run, not automated |

**Not tested:** any real provider or MCP client; a real keychain; a request over TLS; Windows or macOS; arm64; the Tauri command layer (window-label and unlocked checks, and the wiring of MCP to the vault).
