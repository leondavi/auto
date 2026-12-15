---
description: Bugs arm subagent, one Claude Code subagent per module, then report
---
{{task}}

Do the per-module work through subagents, so the modules stay out of your own context. For each module whose tests fail, start a subagent with your Agent tool (subagent type "general-purpose", model "haiku") and give it this instruction, with the module in place of PATH:

> Fix the one bug in toolkit/<module>.py that makes a test in its test file under tests/ fail. Don't change anything under tests/, and change no other file. Fix it in the function that is wrong, which may not be the one the test calls, and don't special-case the tests' inputs: each function's docstring says what it must do. python3 tools/test_module.py toolkit/<module>.py runs its tests. End your reply with exactly one line: MODULE=<file name> FUNCTION=<the function you fixed>

Don't read or edit the modules yourself. Then, from their reports, write FIXES.md.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you did, and anything you are unsure of.
