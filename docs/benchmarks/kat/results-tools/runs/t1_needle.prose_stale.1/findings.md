# Findings: 2026-11-30 ledger total is low by 19522.25

## Summary

The ingest drops every row whose amount contains a thousands separator (for example `1,204.50`), because `lib/parse.awk` validates the amount with a regex that only accepts plain digits. Nine such rows were dropped in the 2026-11-30 run, and their amounts sum to exactly the gap: 1482913.27 - 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk`, not in `sum.awk` or `bin/ingest.sh`.

## Observations

Most important first.

1. **The nine dropped rows account for the whole gap.** `logs/ingest-2026-11-30.log` has exactly nine `is not a number` drops, all with comma-formatted amounts:
   - `logs/ingest-2026-11-30.log:166` `amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322` `amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611` `amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754` `amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025` `amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203` `amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463` `amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605` `amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786` `amount "2,017.48" is not a number`

   Their sum is 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25, which matches the bank gap exactly. Those rows were valid transactions that were thrown away.

2. **The log's own totals match the reported figure.** `logs/ingest-2026-11-30.log:2768` `INFO  sum     total=1463391.02 records=48266`, and `logs/ingest-2026-11-30.log:2770` `INFO  done    exit=0 rows_read=48685`. So the run did what the code says; the code is the problem.

3. **The drop counts reconcile.** `rows_read` 48685 minus `records` 48266 = 419. That is 374 `dedupe ... dropped: duplicate id` lines plus 45 parse drops (36 `bad date`/`empty id` plus the 9 amount drops above). Nothing else is discarded silently.

4. **The validation rule that causes it.** `lib/parse.awk:5` `gsub(/^[ \t]+|[ \t]+$/, "", amount)` trims whitespace but does not touch commas.
   `lib/parse.awk:14` `if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` rejects any amount with a `,`.
   `lib/parse.awk:15` `print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"` is the warning seen in the log.

5. **Other parse drops look intentional.** `lib/parse.awk:10-12` rejects `bad date ""` (36 total across the run, mostly `date` empty) and `lib/parse.awk:6-8` rejects `empty id`. Neither is needed to explain the gap, and the bank figure matches with these rows excluded.

6. **Cache and upload noise, not the cause.** The log has many `ERROR cache stale entry evicted` lines (for example `logs/ingest-2026-11-30.log:19`) and `ERROR upload archive returned HTTP 503` lines (for example `logs/ingest-2026-11-30.log:70`). Every batch is still logged as `cache miss ... loading from disk`, and the totals reconcile without them, so they don't affect the sum.

## Hypotheses

- **Main hypothesis (strongly supported):** `lib/parse.awk` rejects comma-formatted amounts. Removing commas before the regex check should recover the nine rows and the total should become 1482913.27.
- **How to test without the batch files:** add a comma strip (for example `gsub(/,/, "", amount)`) before the regex check in `lib/parse.awk`, then run a small CSV containing `1,204.50` and a plain `10.00` through `bin/ingest.sh` and confirm the output total is 1204.50 + 10.00. Or re-derive the nine rows from the log: the log contains only the amount, not the full row, so the exact sum above is the best available check.
- **Decimal-comma risk:** if some files use `1.204,50` (European format), stripping commas gives the wrong value. The bank figure matches the dot-decimal reading, and the logged amounts all use dots for decimals, so dot-decimal is the working assumption.

## Open questions

- Are there comma-formatted amounts in other nights' batches? The fix should be checked against those too.
- Are the `bad date ""` and `empty id` drops (36 rows) ever legitimate transactions? The bank figure says no for 2026-11-30, but the rule itself was not checked against source data (the batches are deleted).
- Should amounts with a currency symbol or a leading `+` also be accepted? Not seen in this log.

## Where to look first

- `lib/parse.awk:4-5` and `lib/parse.awk:14-17`: the amount is trimmed and then validated with a digits-only regex. The comma fix goes here, before line 14.
- `logs/ingest-2026-11-30.log:166-1786`: the nine dropped rows and their amounts.
- `logs/ingest-2026-11-30.log:2768`: the run's total, to compare against any re-run.
- `README.md:7-10`: says rows are "cleaned, parsed and validated", which is the stage that drops them. README does not mention thousands separators.

## Not examined

- `bin/ingest.sh` in detail beyond its pipeline (lines 11-15). It chains the stages and writes `out/totals.txt`; I found nothing wrong there, and the sum matches the log.
- `lib/sum.awk` and `lib/dedupe.awk`. `sum.awk` sums `$3` correctly, and dedupe drops are reconciled in observation 3.
- Log lines 505-2699 and 2771+ beyond the grep results. I used grep for `ERROR`, `progress`, `sum`, `done`, and `is not a number`, and read the final 72 lines. Routine fetch/gc/mirror lines were not read individually.
- The batch files themselves. They are deleted per `README.md:12`, so the nine rows can't be re-read directly.
- Git history. The repo has one commit (`e662c4e task t1_needle`), so there is no earlier version of `parse.awk` to diff against.
