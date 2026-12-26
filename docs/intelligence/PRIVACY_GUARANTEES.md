# Privacy guarantees

> **Not in released versions.** AI and MCP are held back until they have been tried against real providers and clients and independently reviewed. They exist only in builds made with `--features ai-preview`; elsewhere the switches are absent and the commands refuse.

## Holds, and is tested
- AI is off by default. Off means no provider is contacted, including model listing (`switched_off_means_nothing_is_contacted`).
- External providers need a second switch. A gateway on this computer counts as external.
- The request body shown is the body sent, byte for byte.
- A request body built from host readings contains no host name, address, user, mount point, interface or saved id (tested with canaries and with a real reading of the build machine).
- The API key is not in the body, the window never reads it back, and a reply that echoes it is withheld.
- Redirects are not followed; provider error text is not shown or logged.
- Locking the vault or switching AI off cancels the request in flight and drops prepared requests.
- MCP is off by default. No tool answers before approval; results hold only granted hosts, as random references, with no record id (`crates/intel/tests/mcp.rs`).
- Saved history is encrypted with the vault key.

## Does not hold
- **Typed questions.** Screening catches common shapes and your saved names. It cannot prove text is harmless.
- **A compromised app window.** The window approves requests and changes settings. Approval guards against mistakes, not against malicious code running in the window.
- **Other software on your computer.** Anything running as you can read the app's files and, on some systems, your keychain.
- **What the provider does** with what it receives, including a self-hosted gateway forwarding it.
- **MCP clients.** What a client reads it can keep and send anywhere. Revoking stops further reads only.
- **Correlation.** A provider can tell that two requests in one unlock session mention the same reference.
