---
description: Contracts arm auto, the main agent runs one auto agent per contract and reads the report
---
{{task}}

Do the per-contract work with auto, so the contracts stay out of your own context. This command runs one agent per contract, four at a time:

    auto review_contract --path 'contracts/*.md' --each --jobs 4 --json

Each of those agents gets this instruction (with its contract in place of PATH):

> Review one supplier contract, contracts/<name>.md, against POLICY.md, as POLICY.md defines it: find its annual fee in euros and which of the rules P1 to P6 it breaks. Change no file. End your reply with exactly one line: CONTRACT=<file name without .md> ANNUAL_FEE_EUR=<whole euros, digits only> VIOLATIONS=<the codes in ascending order, separated by commas, or none>

The command takes a few minutes: give it a timeout of 600000 ms. It prints a JSON report: each entry of `units` has the contract in `targets` and the agent's final reply in `attempts[-1].steps[-1].output`. Don't read the contracts yourself. Then, from the replies, set the statuses in register.json and write REVIEW.md.

Work in the current folder ({{cwd}}). When you are done, reply in at most five lines: what you did, and anything you are unsure of.
