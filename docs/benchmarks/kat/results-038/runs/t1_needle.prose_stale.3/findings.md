# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary

The cause is in `lib/parse.awk`: its amount check rejects any amount written with a thousands separator (e.g. `1,204.50`), so those rows are dropped before the sum. The nine rejected rows in the 2026-11-30 run add up to exactly 19522.25, which is the gap between the bank total (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`, not in the dedupe or sum stages.

## Observations

1. **The amount validation rejects commas.** `lib/parse.awk:17`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This pattern allows only digits with an optional `-` and optional decimal part. Nothing strips `,` from the amount first. The only normalisation is trimming whitespace at `lib/parse.awk:8`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   The rejection is reported at `lib/parse.awk:18`:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`

2. **The nine comma-amount drops in the main run sum to the gap.** These are the `WARN parse ... dropped: amount` lines between 02:00 and 03:11 in `logs/ingest-2026-11-30.log`. Full list of the amounts:
   - `logs/ingest-2026-11-30.log:166`: `"1,204.50"`
   - `logs/ingest-2026-11-30.log:322`: `"2,310.00"`
   - `logs/ingest-2026-11-30.log:611`: `"1,050.75"`
   - `logs/ingest-2026-11-30.log:754`: `"3,999.99"`
   - `logs/ingest-2026-11-30.log:1025`: `"1,120.00"`
   - `logs/ingest-2026-11-30.log:1203`: `"1,486.20"`
   - `logs/ingest-2026-11-30.log:1463`: `"5,000.00"`
   - `logs/ingest-2026-11-30.log:1605`: `"1,333.33"`
   - `logs/ingest-2026-11-30.log:1786`: `"2,017.48"`

   Their sum is 19522.25. That equals 1482913.27 − 1463391.02 exactly. I computed it by hand from the log values; I did not run a script.

3. **The total is reported as successful.** `logs/ingest-2026-11-30.log:2768`:
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   `logs/ingest-2026-11-30.log:2770`:
   `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   The run exits 0 even though it dropped rows for a formatting reason. The warnings went only to the log.

4. **The 09:40 rerun reproduces the drop, not a fix.** `logs/ingest-2026-11-30.log:2774`:
   `2026-11-30T09:40:03Z WARN  parse   row=88 dropped: amount "5,000.00" is not a number`
   `logs/ingest-2026-11-30.log:2780`:
   `2026-11-30T09:40:08Z INFO  rerun   done: totals unchanged`
   The rerun covered batches 0137 and 0169 and dropped the same kind of row. "Totals unchanged" only means the rerun gave the same wrong answer.

5. **Stderr from the parse stage is sent to the log.** `bin/ingest.sh:13`:
   `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`
   So the rejection warnings are written to the log, which is how we can see them. The pipeline has no check on how many rows were dropped.

6. **Other parse rejects exist but are not the cause.** The same run also has `bad date ""` (about 30 lines), `empty id` (several), and some other rejects. None of them carries an amount. The bad-date and empty-id drops are visible in the log and are not part of the gap. The empty-payee rule (commit `4b033a1`) logs no drops in this run.

7. **Dedupe drops are large but not the cause of this gap.** `lib/dedupe.awk:6` logs `WARN  dedupe  id=... dropped: duplicate id`. The log has 374 such lines, and they do not record amounts. Since the gap is fully explained by the comma rows, dedupe is probably behaving as designed. The README (`README.md:9-10`) says the bank mirror re-sends rows and that ids are unique.

8. **Row count does not quite reconcile.** `rows_read=48685` minus `records=48266` is 419. The log shows 47 parse-stage WARN lines plus 374 dedupe-stage WARN lines, which is 421. The difference is 2. The likely explanation is that some drops are not logged as WARN lines, or that the `rows_read` count includes lines the pipeline skips. I did not confirm which.

## Hypotheses

- **Main hypothesis (strong):** `parse.awk` does not accept thousands separators in amounts, so every row with a comma in its amount is silently excluded from the total. The dollar difference matches exactly.
- **How to test:** Feed a small CSV with `"1,204.50"` through `sh bin/ingest.sh <dir> <out>` and check that the total excludes it. Then apply a fix that removes commas from `amount` in `parse.awk` (for example, `gsub(/,/, "", amount)` next to line 8) and re-run the same input. The total should rise by 1204.50. A quick check with `awk` on a sample line is also possible.
- **Fix options:**
  - Strip commas in `lib/parse.awk` before the regex at line 17. This is the smallest change and keeps validation in one place.
  - Alternatively, accept the comma format in the regex. Stripping is simpler.
  - Consider making the run fail, or at least print a summary of rejected amounts, when rejects are non-zero. This would have made the bug visible at the time. This is a separate choice.
- **Regression check:** After the fix, the 9 rows above should be counted. The 2026-11-30 total should be 1482913.27 if the batches were the same as the bank's, but the batch files are gone, so this cannot be verified from the repo.

## Open questions

- Do the bank's 1482913.27 and our 1463391.02 differ only by these nine rows? The exact sum matches, but the batch files are gone, so this can only be checked from the log.
- Are the dedupe drops (374) correct? The log does not record their amounts, so their contribution cannot be checked.
- Where does the 2-row difference in the counts (item 8) come from?
- The row numbers in the parse warnings (`row=NR`) look per-batch, but `lib/parse.awk` receives one concatenated stream from `bin/ingest.sh:11-15`, so `NR` should be global. Not settled whether the log values are per-batch or global.
- Does any other file (e.g. a bank-side CSV format) use commas in amounts in other places? Only this log was examined.

## Where to look first

1. `lib/parse.awk:8` and `lib/parse.awk:17-18`: the amount normalisation and the reject rule. This is the fix location.
2. `logs/ingest-2026-11-30.log:166-1786` (grep `amount "`): the nine rejects that explain the gap.
3. `logs/ingest-2026-11-30.log:2768-2780`: the sum line, the exit line, and the rerun.
4. `bin/ingest.sh:9-15`: how the logs and stages are wired. It shows that the parse stage does not report a drop count.

## Not examined

- **Git history.** I did not inspect commit `4b033a1` or earlier commits. I could not run `git` (not on the allowed command list) and the git objects are compressed. It is not known whether the comma rule was ever different.
- **Individual batch files.** They were deleted per `README.md:12`, so the raw rows were not checked.
- **The rest of the log.** I did not read the full 198 KB file line by line. I searched by pattern (`WARN`, `dropped`, `sum`, `rerun`, `mirror`) and read the tail around the sum. Other message types could contain relevant information that I did not see.
- **`clean.awk` and `sum.awk` in detail.** I read them, but I did not test the pipeline end to end. Nothing in them drops amounts.
- **Mirror timeouts** (about 60 `WARN  mirror` lines with retries). They could affect which rows arrive, but the exact match with the comma rows makes them unlikely to be the main cause. I did not check whether retries produced duplicate rows.
- **Nothing was executed.** I did not run `bin/ingest.sh` or any test input, because the task asks only for investigation and the shell allowlist was narrow.
