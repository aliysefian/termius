# Platform security

| | Linux | Windows | macOS |
|---|---|---|---|
| Built and tested | Yes | **Not yet** (CI will on push) | **Not yet** |
| MCP | Yes, kernel 6.7+ | **Disabled** | **Disabled** |
| Provider key store | Secret Service | Credential Manager | Keychain |
| Who else can read the key | Usually any process of your user while the keyring is unlocked | Any process of your user | Other apps are prompted |

The "who else" row describes the usual behaviour of these stores; it was not tested here.

## The MCP adapter's sandbox (Linux)
`sshvault mcp` connects to the app, closes every other inherited file, then before reading anything from the client:
- becomes non-dumpable and sets `no_new_privs`;
- applies Landlock (ABI 4, required in full): all filesystem access and TCP bind and connect are denied;
- applies a seccomp allow-list: reading and writing open descriptors, memory, time and signals to itself. Creating sockets, running programs, starting threads or processes and signalling others fail.

If any step fails it exits. `crates/mcp/tests/sandbox.rs` checks these denials inside a sandboxed process, and `tests/mcp_adapter.rs` runs the built program end to end. Only x86-64 has been run.

**What the sandbox is for:** it limits the damage from a fault in the adapter, the one piece that faces the client. It does **not** confine the client, and it does not separate the app from other programs of your user.

## AI provider requests
No OS isolation: the code runs inside the app. The guarantee is that it has no route to credentials and sends only typed data; it does not survive arbitrary code execution inside SSHVault. A model receives no tools.
