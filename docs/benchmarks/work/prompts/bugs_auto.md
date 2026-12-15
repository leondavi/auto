---
description: Bugs arm auto, the main agent runs one auto agent per module and reads the report
---
{{task}}

Do the per-module work with auto, so the modules stay out of your own context. This command runs one agent per module, four at a time, and checks each module with tools/test_module.py (retrying once when its tests fail):

    auto fix_module --path toolkit/<module>.py --path toolkit/<module>.py ... --each --jobs 4 --json

List with --path every module whose tests fail. Each of those agents gets this instruction (with its module in place of PATH):

> Fix the one bug in toolkit/<module>.py that makes a test in its test file under tests/ fail. Don't change anything under tests/, and change no other file. Fix it in the function that is wrong, which may not be the one the test calls, and don't special-case the tests' inputs: each function's docstring says what it must do. python3 tools/test_module.py toolkit/<module>.py runs its tests. End your reply with exactly one line: MODULE=<file name> FUNCTION=<the function you fixed>

The command takes a few minutes: give it a timeout of 600000 ms. It prints a JSON report: each entry of `units` has the module in `targets` and the agent's final reply in `attempts[-1].steps[-1].output`. Don't read or edit the modules yourself. Then, from the replies, write FIXES.md.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you did, and anything you are unsure of.
