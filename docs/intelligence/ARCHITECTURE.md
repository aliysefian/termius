# Architecture

```mermaid
flowchart TB
  subgraph app[SSHVault process]
    UI[Intelligence page] -->|intel_* commands, main window only| CMD[commands/intelligence.rs]
    CMD --> HM[hostmetrics engine] --> SSH[existing SSH login and vault]
    HM -->|Sample| F["intelligence.rs: facts() keeps numbers only"]
    subgraph crate[crate sshvault-intel: cannot import the app]
      R[rules] --> C[contract: SafeContext] --> G[gateway: prepare, approve, send]
    end
    F --> R
    F --> H[(history, encrypted with the vault key)]
    MT["intel_mcp.rs: local socket"] --> M["crate: mcp tools and approval"]
    M --> C
  end
  G -->|HTTPS, or HTTP to this computer| P[AI provider]
  P -->|text| UI
  X[MCP client] -->|stdio| A["sshvault mcp: sandboxed relay, crate sshvault-mcp"] -->|unix socket| MT
```

## Data flow of one request
1. **Collect** (on request): `hostmetrics` runs its fixed script. `facts()` reduces the sample to numbers.
2. **Assess:** deterministic rules give findings and a score. This works with AI off.
3. **Prepare:** the gateway checks the switches and destination, screens any typed question, replaces hosts by random references, builds `SafeContext` under the privacy profile, and serialises the exact request body. It is kept for 5 minutes under an id.
4. **Show:** the Data Sharing Inspector displays that body, its hash and destination.
5. **Send:** by id only, once. Settings are checked again. The key is added as a header.
6. **Resolve:** the window replaces references with saved names for display. Nothing resolved is sent back.
7. **Record:** event, provider, model, counts and token usage. No content.

## Boundaries
| Boundary | Enforced by |
|---|---|
| AI code cannot read the vault, keychain entries of the vault, SSH or databases | Cargo dependency graph; `crates/intel/tests/isolation.rs` |
| Only approved fields reach a model | `contract.rs` types have no free-text field |
| A provider's model can do nothing | No tools are sent; replies are read as text only |
| An MCP client only reads what was approved | `mcp.rs`: approval, permissions, host scope, expiry, rate limit |
| The MCP adapter cannot reach files, network or programs | Landlock and seccomp, Linux |
| A key goes only where it was entered for | Key stored with its origin; redirects refused |

Apart from the adapter, these are boundaries in code, **not** operating-system isolation. See `CROSS_PLATFORM_SECURITY.md`.

## Interfaces
- Three request formats in `providers.rs` (OpenAI-compatible, Anthropic, Gemini), chosen by `ApiMode`. This is an enum rather than the `AiProvider` trait sketched in the brief: the three differ only in URL, headers and two JSON shapes.
- `SecretStore` is implemented by the app, so the crate never links a keychain.
