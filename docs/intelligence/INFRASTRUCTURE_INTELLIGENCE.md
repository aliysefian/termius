# Infrastructure Intelligence

Open **Insights** in the side rail. Under Overview, choose SSH hosts and press Check. No AI is needed.

A check reads host figures and, on Linux, counts Docker or Podman containers and systemd services by state with a fixed command. Names are counted on the host and not sent back. If a runtime or systemd cannot be read, the result says so.

| Rule | Warning | Critical |
|---|---|---|
| Fullest disk | 80% | 90% |
| Disk growth in about a day | 5 points | |
| Memory | 85% | 95% |
| CPU | 90% | 98% |
| Swap | 50% | |
| Load per CPU | 150% | 300% |
| I/O wait | 20% | |
| CPU temperature | 85 °C | 95 °C |
| Unhealthy containers | 1 | |
| Restarting containers | 1 | |
| Failed services | 1 | 5 |
| Restarting services | 1 | |
| Host could not be read | | yes |

Score = 100 − 30 per critical − 10 per warning; a host that cannot be read scores 0; nothing measured means no score. A failed read (including a failed login) shows as offline with the error beside it.

## History and background checks
With **Keep history** on (the default), each check is saved encrypted with the vault key (7 days by default, at most 90). **Timeline** lists what changed and compares a host with an earlier check. A change following another does not show it caused it.

Background checks are off by default. When on, the chosen hosts are read every 15 minutes, hour or 6 hours while SSHVault is open and unlocked. This logs in to those hosts without you pressing anything.

## Topology
The Topology page colours hosts by their last health, filters by it, and lists what is reached through a host by saved jump-host links. Only saved links are used.
