---
description: Bugs arm auto, one unit of --each, fix the bug in one module
---
Fix the one bug in {{path}} that makes a test in its test file under tests/ fail. Don't change anything under tests/, and change no other file. Fix it in the function that is wrong, which may not be the one the test calls, and don't special-case the tests' inputs: each function's docstring says what it must do. python3 tools/test_module.py {{path}} runs its tests. End your reply with exactly one line: MODULE=<file name> FUNCTION=<the function you fixed>
