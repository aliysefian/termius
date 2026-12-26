# Tool registry

> **Not in released versions.** AI and MCP are held back until they have been tried against real providers and clients and independently reviewed. They exist only in builds made with `--features ai-preview`; elsewhere the switches are absent and the commands refuse.

Defined in `src-tauri/crates/intel/src/mcp.rs`; offered over MCP only (AI provider requests carry no tools). All are read-only and answer from data the app already holds. Each has a strict input schema and an output schema.

| Tool | Needs | Returns |
|---|---|---|
| `list_visible_hosts` | hosts:discover | opaque references |
| `get_host_health` | health:read | status, age of the check |
| `get_cpu_summary` | metrics:read | CPU %, load per CPU |
| `get_memory_summary` | metrics:read | memory %, swap % |
| `get_disk_summary` | metrics:read | fullest disk % |
| `get_container_health` | containers:read | counts by state |
| `get_service_health` | services:read | counts by state |
| `get_infrastructure_findings` | health:read | rule, category, severity |
| `get_health_trends` | snapshots:read + health:read | changes between saved checks |
| `compare_safe_snapshots` | snapshots:read + health:read | two checks of one host |
| `get_safe_dependency_graph` | topology:read | saved jump-host links between granted hosts |

- Hosts appear as `host_xxxxxxxx`, random per session.
- Figures are rounded to 5% and follow the privacy profile: **Strict** returns none, whatever the permissions.
- Findings about containers or services also need that permission.
- There are no network, database, backup, TLS or incident tools: SSHVault does not collect that data.
- There is no tool that writes, executes, reads files or opens sessions.
