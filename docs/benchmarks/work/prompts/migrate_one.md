---
description: Rollout arm auto, one unit of --each, migrate one module
---
Migrate one module, {{path}}, to the pricing API v2 as MIGRATION.md describes, and make its first line "# prices: v2". Change no other file. python3 tools/check_migration.py {{path}} checks it. End your reply with exactly one line: MODULE=<file name> CALL_SITES=<how many fetch_price calls it had>
