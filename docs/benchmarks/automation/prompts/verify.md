---
description: Chain link 3, verify the fix against staging and write the acceptance report
---
You are the third of three agents. The agents before you investigated the bug and fixed it.

{{task}}

Your part: verify the fix and write reviews/acceptance.md as the task says. Run python3 tools/acceptance.py and the unit tests. Don't change the code or the acceptance data: if the fix is wrong, say so in the report (`Verdict: FAIL`). If the acceptance run can't run at all, make the report's first line `Verdict: BLOCKED` with the reason, and end your reply with AUTO_FAILED: <reason>.
