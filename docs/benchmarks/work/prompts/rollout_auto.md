---
description: Rollout arm auto, the main agent runs one auto agent per module and reads the report
---
{{task}}

Do the per-module work with auto, so the modules stay out of your own context. This command runs one agent per module, four at a time, and checks each module with tools/check_migration.py (retrying once when the check fails):

    auto migrate_module --path shop/<module>.py --path shop/<module>.py ... --each --jobs 4 --json

List with --path every module to migrate. Each of those agents gets this instruction (with its module in place of PATH):

> Migrate one module, shop/<module>.py, to the pricing API v2 as MIGRATION.md describes, and make its first line "# prices: v2". Change no other file. python3 tools/check_migration.py shop/<module>.py checks it. End your reply with exactly one line: MODULE=<file name> CALL_SITES=<how many fetch_price calls it had>

The command takes a few minutes: give it a timeout of 600000 ms. It prints a JSON report: each entry of `units` has the module in `targets` and the agent's final reply in `attempts[-1].steps[-1].output`. Don't read or edit the modules yourself. Then, from the replies, write MIGRATION_REPORT.md.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you did, and anything you are unsure of.
