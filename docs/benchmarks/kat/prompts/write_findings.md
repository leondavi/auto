---
description: Hand findings to the next agent as findings.md with file:line references
---
# Findings for the next agent

The next agent will read your findings so it doesn't have to redo your
investigation. Write them to `findings.md` in the current folder (the only file
you may create), in this shape:

- **Summary:** one or two sentences, where things stand.
- **Observations:** things you saw, most important first. For each, give the
  file and line number (`path:line`) and quote the line exactly.
- **Hypotheses:** what you think the cause is, if not proven, and how to test it.
- **Open questions:** what you could not settle.
- **Where to look first:** files and why.
- **Not examined:** what you did not look at closely, and why.

Keep it under about 12 KB.

After writing findings.md, reply in one line: the next agent reads the file,
not your reply.
