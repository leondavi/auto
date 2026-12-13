---
description: Triage arm auto, the main agent runs one auto agent per log and reads the report
---
{{task}}

Do the per-service work with auto, so the logs stay out of your own context. This command runs one agent per log, four at a time:

    auto triage_log --path 'logs/*.log' --each --jobs 4 --json

Each of those agents gets this instruction (with its log in place of PATH):

> Triage one service from its log, logs/<service>.log, as RUNBOOK.md defines it: find the first request that failed for good, its root cause, and the time of the log line that says it failed for good, converted to UTC (HH:MM:SS). Change no file. End your reply with exactly one line: SERVICE=<name> CAUSE=<cause> FIRST_FAILURE_UTC=<HH:MM:SS>

The command takes a few minutes: give it a timeout of 600000 ms. It prints a JSON report: each entry of `units` has the log in `targets` and the agent's final reply in `attempts[-1].steps[-1].output`. Don't read the logs yourself. Then, from the replies, apply the config changes and write incidents.md.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you did, and anything you are unsure of.
