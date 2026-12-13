---
description: Bugfix arm subagent, investigate through a Claude Code subagent, then fix
---
{{task}}

Work in two steps, the way Claude Code delegates:

1. Investigate through a subagent first. Use your Agent tool (subagent type "general-purpose", model "sonnet") and give it the complaints. Ask it to investigate only, changing no file: for each complaint, what goes wrong, where the cause is and where the fix belongs, with file:line references and short quotes. Don't investigate yourself before it reports.
2. Then make the fixes yourself, using its report. Check what you rely on.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you changed, and why.
