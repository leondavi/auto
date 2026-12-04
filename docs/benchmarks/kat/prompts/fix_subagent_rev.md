---
description: Fix a reported problem, first delegating the investigation to a Claude Code subagent (benchmark arm "subagent_rev": a cheap session, a strong subagent)
---
The problem, as reported:

> {{task}}

Work in two steps, the way Claude Code delegates:

1. Investigate through a subagent first. Use your Agent tool (subagent type
   "general-purpose", model "sonnet") and give it the problem as reported. Ask
   it to investigate only, changing no file: what goes wrong, where the cause
   is, and where the fix belongs, with file:line references and short quotes
   of the lines that show it. Do not investigate yourself before it reports.
2. Then make the fix yourself, using its report. Check what you rely on.

The repository is the current folder ({{cwd}}). Change the code, not the logs
or the data. Keep the change small and don't break behaviour that already
works. When you are done, reply in at most five lines: which file(s) you
changed, and why that was the cause.
