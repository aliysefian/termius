# Data classification

| Class | Examples | Where it may go |
|---|---|---|
| Secret | Passwords, keys, passphrases, VMK, recovery key, tokens, provider API keys | Never to a model. A provider key goes only in that provider's auth header |
| Identity | Host names, addresses, user names, labels, group paths, host ids | This computer only. Used locally to screen typed questions |
| Raw | Logs, command output, files, environment, database rows, container inspect | Never; the contract has no place for them |
| Operational | CPU, memory, swap, disk, load | Rounded to 5%, only under Infrastructure Health or Custom |
| Counts | Containers and services by state | Only under Infrastructure Health or Custom; to an MCP client also only with that permission |
| Links | Which granted host is reached through which | MCP with `topology:read` only |
| Derived | Status, rule, category, severity | Shared under every profile (Custom can turn findings off) |
| Pseudonym | `host_xxxxxxxx` | Sent; random, in memory, cleared on lock |
| User text | A typed question | Only if free text is on, and after screening |

Also disclosed by any request: how many hosts were included, the model name, and (to the provider's network) your IP address.

Strict shares status and which rules fired. A fired rule implies a threshold was crossed (for example `disk_full` implies at least 80%).
