# Findings: ledger undercount for 2026-11-30

## Summary

The undercount is explained exactly by nine bank rows whose amounts use a thousands separator (for example `1,204.50`). `lib/parse.awk` rejects any amount that contains a comma, so those rows never reach the sum. The nine dropped amounts add up to 19522.25, which is exactly the gap between the bank (1482913.27) and out/totals.txt (1463391.02). The fix belongs in `lib/parse.awk`: normalise the amount (strip commas) before validating it.

## Observations

Most important first.

1. **The nine dropped rows account for the whole gap.** All nine are in the nightly run, before the `done` line. Each is logged by `parse.awk` as a rejected amount:
   - `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `2026-11-30T02:08:42Z WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611`: `2026-11-30T02:15:51Z WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754`: `2026-11-30T02:19:17Z WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025`: `2026-11-30T02:26:30Z WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203`: `2026-11-30T02:31:12Z WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `2026-11-30T02:37:45Z WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605`: `2026-11-30T02:41:30Z WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786`: `2026-11-30T02:46:45Z WARN  parse   row=78 dropped: amount "2,017.48" is not a number`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**. The bank total minus ours is 1482913.27 − 1463391.02 = **19522.25**.

2. **The rejecting check is the amount regex.** `lib/parse.awk:8` strips only leading and trailing whitespace from the amount:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`

   `lib/parse.awk:17` then requires a plain decimal, with no commas allowed:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`

   Line 18 logs the rejection and skips the row: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`

3. **The final totals line shows the same count.** `logs/ingest-2026-11-30.log:2768`: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`. Line 2770 gives `done    exit=0 rows_read=48685`. The gap of 419 rows is the sum of parse and dedupe drops. The run exits 0 with no error, so nothing flagged the loss.

4. **The rejection is silent in the totals.** `bin/ingest.sh:13` sends parse warnings to the log, and `bin/ingest.sh:15` writes only the sum to `out/totals.txt`. No count of rejected amounts or rejected value is written with the total, so the undercount is visible only in the log.

5. **A later rerun shows the same bug.** `logs/ingest-2026-11-30.log:2771`: `2026-11-30T09:40:01Z INFO  rerun   requested by ops: batches 0137 0169`. Lines 2774 and 2778 drop two more comma-amount rows (`"5,000.00"`, `"2,017.48"`). Line 2780 says `rerun   done: totals unchanged`. The rerun does not write totals to a file and does not say what it compared, so "unchanged" is unclear.

6. **A recent commit touched parse.awk but not the amount check.** `ed078ba` (the HEAD commit) added the empty-payee drop and the header comment. It did not change the amount regex. `git show ed078ba -- lib/parse.awk` confirms this.

## Hypotheses

- **H1 (main, strongly supported):** `lib/parse.awk` should remove thousands separators from `amount` before the numeric check, for example with `gsub(/,/, "", amount)` after line 8. The nine rows would then be accepted, and the sum would rise by 19522.25 to 1482913.27, matching the bank. This is consistent with the exact arithmetic above.
  - *Test:* rerun the pipeline on the original batch files if they exist (they were deleted, so probably not). Failing that, feed a synthetic CSV with `1,204.50` through `sh bin/ingest.sh` and check the total rises by 1204.50.
- **H2 (less likely, not needed for this gap):** the "duplicate id" drops in `lib/dedupe.awk` could be wrong if the mirror re-sends differ in amount. The nine-row sum already matches exactly, so this is not the cause of this discrepancy. It is still worth a check.

## Open questions

- Were the rejected rows' amounts really stored with commas in the bank CSV, or did the logging or the CSV quoting add them? The log shows the value as `"1,204.50"` with quotes, which points to the batch file itself. The batch files are deleted, so this cannot be confirmed from the repo.
- Should the fix also make any other unparseable amount fail the run, rather than being logged and skipped? The log shows the run exiting 0 despite the loss.
- What does the 09:40 rerun's "totals unchanged" compare? It is not clear from the log or the code.
- The log has `ERROR cache   stale entry evicted` and `ERROR upload   archive returned HTTP 503` lines, plus many chunk-size lines that do not add up to the `bytes=` value. I did not check whether these affect the data.

## Where to look first

1. `lib/parse.awk` lines 8 and 17. This is where the commas must be handled. Line 8 is the best place to normalise (`gsub(/,/, "", amount)`), placed before the regex on line 17.
2. `logs/ingest-2026-11-30.log` lines 166–1786: the nine rejected rows and their row numbers. Useful for building a regression test.
3. `bin/ingest.sh` line 13: parse stderr goes to the log. The totals file has no record of rejects.

## Not examined

- `lib/dedupe.awk` and `lib/clean.awk` in depth. Both were read, but I did not check whether dedupe drops any legitimate row. The gap is explained without them.
- The 419-row difference between rows read and records counted. The log does not break it down by parse and dedupe, and it does not affect the amount gap.
- Batch files: they were deleted and are not in the repo, so no row was checked against source data.
- Git history beyond the HEAD commit. Only `ed078ba` was checked.
- No code was run. The explanation rests on the log and on reading the awk code.
