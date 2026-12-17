# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary

The cause is that `lib/parse.awk` rejects any amount written with a thousands separator (e.g. `1,204.50`). Nine such rows were dropped at parse time. Their amounts sum to exactly 19522.25, which equals the gap between the bank (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`: strip commas from `amount` before the numeric check.

## Observations

Most important first.

1. **Parse validation rejects comma amounts.** The amount check is at `lib/parse.awk:14`:
   ```
   if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {
   ```
   It has no allowance for `,` grouping. The only amount normalization is whitespace trimming at `lib/parse.awk:5`:
   ```
     gsub(/^[ \t]+|[ \t]+$/, "", amount)
   ```

2. **Nine rows were dropped for this reason.** The log has 9 lines of the form `WARN  parse   row=N dropped: amount "X,XXX.XX" is not a number`. Examples:
   - `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `... WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `... WARN  parse   row=104 dropped: amount "5,000.00" is not a number`

   The 9 amounts are 1204.50, 2310.00, 1050.75, 3999.99, 1120.00, 1486.20, 5000.00, 1333.33, 2017.48. They sum to 19522.25. The bank-minus-ours gap is 1482913.27 − 1463391.02 = 19522.25. The match is exact.

3. **The total and row counts reconcile.** The final sum line is `logs/ingest-2026-11-30.log:2768`: `INFO  sum     total=1463391.02 records=48266`. The end line is `logs/ingest-2026-11-30.log:2770`: `INFO  done    exit=0 rows_read=48685`. 48685 − 48266 = 419. That equals 45 parse drops (9 comma-amount + 36 other `bad date`/`empty id` warnings) plus 374 dedupe drops.

4. **Dedupe drops are numerous but consistent with the bank.** `lib/dedupe.awk:5` drops by `id` alone:
   ```
     if (seen[id]++) {
   ```
   There are 374 `WARN  dedupe ... dropped: duplicate id` lines. The log does not record amounts for dropped duplicates, so we cannot prove they are true mirror re-sends. Because the bank gap equals the comma-amount sum exactly, the dedupe drops do not appear to be the cause. This is an inference, not a direct check.

5. **Other error-level log lines are unrelated to the total.** There are `ERROR cache stale entry evicted` lines and `ERROR upload archive returned HTTP 503` lines (e.g. `logs/ingest-2026-11-30.log:19`, `:70`). These do not appear to change the sum. The run still ended with `exit=0`.

6. **Silent-failure design issue.** `bin/ingest.sh:13` sends parse warnings to the log, and `bin/ingest.sh:15` writes the total with no check on dropped rows. A run with rejected rows still exits 0 and produces a normal-looking total. Relevant line:
   ```
     | awk -f "$here/lib/parse.awk" 2>>"$log" \
   ```

7. **Row numbers are global, not per file.** `lib/parse.awk:7`, `:11`, `:15` use `NR`, but input is `cat "$src"/*.csv` in one stream (`bin/ingest.sh:11`). The `row=N` in logs is therefore a global stream position, not a position within a batch file. This only matters for locating rows, which is useful for the fix's verification.

## Hypotheses

- **H1 (strong, consistent with all evidence):** Comma-grouped amounts fail `lib/parse.awk:14` and are dropped. Fix by stripping commas before the regex check.
  - Test: after the fix, feed a CSV with `amount` `"1,204.50"` and confirm it is accepted and summed as 1204.50. Feed the 9 values listed above and confirm the sum increases by 19522.25 from the baseline.
  - Also confirm no other amount format is silently changed (e.g. `1.204,50` European style, which the fix should not guess at).
- **H2 (less likely):** Dedupe by `id` alone drops legitimate distinct transactions that share an id. Not supported by the sum match, but unverified because amounts of dropped duplicates are not logged.
  - Test: if batch files are ever recovered, compare amounts of rows that share an id.

## Open questions

- The batch files are deleted, so the raw rows for the 9 comma amounts cannot be inspected. The conclusion rests on the log warnings plus the exact sum match.
- Whether the bank counts the 374 dedupe drops the same way we do. The bank total matching with those drops excluded supports it, but does not prove it.
- Whether other batches (past or future) contain comma amounts that were accepted by some other path. Grep found no such accepted-with-comma lines in this log.
- Whether `amount` with a leading `+` or a currency symbol also appears. The log shows none of these.

## Where to look first

1. `lib/parse.awk`, lines 4–5 and 14. Strip `,` from `amount` (e.g. after the existing `gsub` at line 5) before the `!~` check at line 14. This is the fix location.
2. `logs/ingest-2026-11-30.log`, lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786. These are the 9 comma-amount drops.
3. `logs/ingest-2026-11-30.log`, lines 2768–2770. The total, record count, and reconciling `rows_read`.
4. `lib/dedupe.awk`, line 5. Dedupe by id only. Not the cause, but a possible second source of lower totals if the mirror assumption is wrong.
5. `bin/ingest.sh`, lines 11–15. Pipeline order. Parse runs before dedupe and sum. No dropped-row check exists here.

## Not examined

- `.git` history. Only one commit (`40a9926 task t1_needle`) is present, so there is no earlier version to diff against.
- `ERROR cache stale entry evicted` and HTTP 503 upload paths. These do not touch the sum, so I did not trace them.
- `bin/ingest.sh` behaviour with `INGEST_LOG` unset (it logs to stderr). Not relevant to the total.
- No tests exist in the repo. I did not run the pipeline: the batch input is gone, and I was told not to change files. Figures above come from reading the log and doing the arithmetic.
