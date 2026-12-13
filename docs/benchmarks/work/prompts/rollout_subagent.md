---
description: Rollout arm subagent, one Claude Code subagent per module, then report
---
{{task}}

Do the per-module work through subagents, so the modules stay out of your own context. For each module to migrate, start a subagent with your Agent tool (subagent type "general-purpose", model "haiku") and give it this instruction, with the module in place of PATH:

> Migrate one module, shop/<module>.py, to the pricing API v2 as MIGRATION.md describes, and make its first line "# prices: v2". Change no other file. python3 tools/check_migration.py shop/<module>.py checks it. End your reply with exactly one line: MODULE=<file name> CALL_SITES=<how many fetch_price calls it had>

Don't read or edit the modules yourself. Then, from their reports, write MIGRATION_REPORT.md.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you did, and anything you are unsure of.
