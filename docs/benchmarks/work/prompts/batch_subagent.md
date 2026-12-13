---
description: Batch arm subagent, split the files across Claude Code subagents, then check
---
{{task}}

Split the work across subagents. Use your Agent tool (subagent type "general-purpose", model "sonnet") to start four subagents, each converting a quarter of the files in configs/ (name its files in its prompt), following docs/CONFIG_SCHEMA.md exactly and checking each output with tools/validate.py. When they are done, check every output yourself.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you did, and anything you are unsure of.
