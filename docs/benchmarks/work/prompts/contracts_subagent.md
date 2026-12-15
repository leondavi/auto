---
description: Contracts arm subagent, one Claude Code subagent per contract, then report
---
{{task}}

Do the per-contract work through subagents, so the contracts stay out of your own context. For each contract, start a subagent with your Agent tool (subagent type "general-purpose", model "haiku") and give it this instruction, with that contract in place of PATH:

> Review one supplier contract, contracts/<name>.md, against POLICY.md, as POLICY.md defines it: find its annual fee in euros and which of the rules P1 to P6 it breaks. Change no file. End your reply with exactly one line: CONTRACT=<file name without .md> ANNUAL_FEE_EUR=<whole euros, digits only> VIOLATIONS=<the codes in ascending order, separated by commas, or none>

Don't read the contracts yourself. Then, from their reports, set the statuses in register.json and write REVIEW.md.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you did, and anything you are unsure of.
