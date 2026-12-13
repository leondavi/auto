---
description: Feature arm subagent, implement, have a Claude Code subagent review, fix
---
{{task}}

Work in three steps:

1. Make the change yourself.
2. Then have it reviewed by a subagent. Use your Agent tool (subagent type "general-purpose", model "sonnet"). Ask it to check your change against the request and the documents it points to, item by item, run the tests, and report every gap it finds, changing no file.
3. Fix what it found.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you did, and anything you are unsure of.
