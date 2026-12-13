---
description: Triage arm subagent, one Claude Code subagent per service, then report
---
{{task}}

Do the per-service work through subagents, so the logs stay out of your own context. For each service, start a subagent with your Agent tool (subagent type "general-purpose", model "haiku") and give it this instruction, with that service's log in place of PATH:

> Triage one service from its log, logs/<service>.log, as RUNBOOK.md defines it: find the first request that failed for good, its root cause, and the time of the log line that says it failed for good, converted to UTC (HH:MM:SS). Change no file. End your reply with exactly one line: SERVICE=<name> CAUSE=<cause> FIRST_FAILURE_UTC=<HH:MM:SS>

Don't read the logs yourself. Then, from their reports, apply the config changes and write incidents.md.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you did, and anything you are unsure of.
