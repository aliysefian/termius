# Infrastructure Intelligence

Open **Insights** in the side rail. Under Overview, choose SSH hosts and press Check. No AI is needed and nothing runs in the background.

| Rule | Warning | Critical |
|---|---|---|
| Fullest disk | 80% | 90% |
| Memory | 85% | 95% |
| CPU | 90% | 98% |
| Swap | 50% | |
| Load per CPU | 150% | 300% |
| I/O wait | 20% | |
| CPU temperature | 85 °C | 95 °C |
| Host could not be read | | yes |

Score = 100 − 30 per critical − 10 per warning; a host that cannot be read scores 0; nothing measured means no score. A failed read (including a failed login) shows as offline with the error beside it.
