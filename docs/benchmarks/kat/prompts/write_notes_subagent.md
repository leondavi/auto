---
description: Write release notes from changelog fragments, first delegating the reading to a Claude Code subagent (benchmark arm "subagent")
---
{{task}}

Work in two steps, the way Claude Code delegates:

1. First use your Agent tool (subagent type "general-purpose", model "haiku")
   to read every fragment in `fragments/` and STYLE.md, and to report back what
   each fragment says and which rules of STYLE.md apply. It changes no file.
2. Then write `notes.md` in the current folder yourself, from its report, so it
   follows STYLE.md exactly. Don't change any other file.
