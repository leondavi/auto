---
description: Triage arm auto, one unit of --each, triage one service's log
---
Triage one service from its log, {{path}}, as RUNBOOK.md defines it: find the first request that failed for good, its root cause, and the time of the log line that says it failed for good, converted to UTC (HH:MM:SS). Change no file. End your reply with exactly one line: SERVICE=<name> CAUSE=<cause> FIRST_FAILURE_UTC=<HH:MM:SS>
