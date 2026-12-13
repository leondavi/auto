---
description: Research arm subagent, gather through a Claude Code subagent, then answer
---
{{task}}

Work in two steps, the way Claude Code delegates:

1. Gather the evidence through a subagent first. Use your Agent tool (subagent type "general-purpose", model "sonnet") and give it the task. Ask it to find, for every item the answer needs, the passage that settles it, with the file name and the exact words, changing no file. Don't read the documents yourself before it reports.
2. Then write the answer yourself from its report. Check what you rely on.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you did, and anything you are unsure of.
