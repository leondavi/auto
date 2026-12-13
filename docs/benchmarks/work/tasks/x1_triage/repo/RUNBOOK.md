
# Outage runbook

## Finding a service's root cause

A request may be tried several times. It **failed for good** when its last attempt failed and nothing later succeeded for it: each service's log says so in its own words (look at a few lines of each log first: the services use different log formats).

The **root cause** of a service's outage is the cause of its **first** request that failed for good: the `cause` on that request's failed attempts. Ignore transient failures that later succeeded, and failures after the first.

Log times: services log in their own time zone. A time with `Z` is UTC; `+02:00` is two hours ahead of UTC. The syslog-style logs (no year, no zone) come from hosts on UTC+02:00, except `search`, which runs on UTC.

## What to do about each cause

| Cause | Action | Config change in `config/services.json` |
|---|---|---|
| TIMEOUT_DB | Raise db_timeout_ms to 5000 | `db_timeout_ms`: 5000 |
| TLS_EXPIRED | Turn on tls_auto_renew | `tls_auto_renew`: true |
| RATE_LIMITED | Page the vendor | none |
| DISK_FULL | Set log_retention_days to 3 | `log_retention_days`: 3 |
| OOM_KILLED | Raise memory_mb to 2048 | `memory_mb`: 2048 |
| DNS_FAIL | Page network on-call | none |

Change nothing else in the config.
