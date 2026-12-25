# MCP

**Not implemented.** SSHVault has no MCP server, listener or client access, and there is nothing to enable or revoke.

It waits on an OS-isolated adapter process (see `CROSS_PLATFORM_SECURITY.md`). Do not substitute the CLI socket: it can run commands on hosts and was not designed for agents.
