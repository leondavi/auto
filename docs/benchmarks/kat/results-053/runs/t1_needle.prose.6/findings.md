# Findings: 2026-11-30 ledger undercount

## Summary

The run undercounted by exactly the sum of nine amounts written with thousands separators (for example `1,204.50`). `lib/parse.awk` rejects any amount containing a comma, so those rows are dropped before dedupe and sum. The fix belongs in `lib/parse.awk`, where amounts are normalised and validated. No file in the repo has been changed.

## Observations

1. **Gap equals the nine comma-amount drops (arithmetic check).**
   Bank 1482913.27 − our total 1463391.02 = 19522.25.
   The nine dropped amounts (log lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786) are 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25. The match is exact to the cent.
   The log lines, quoted exactly:
   - `/private/.../work/logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `2026-11-30T02:08:42Z WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611`: `2026-11-30T02:15:51Z WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754`: `2026-11-30T02:19:17Z WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025`: `2026-11-30T02:26:30Z WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203`: `2026-11-30T02:31:12Z WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `2026-11-30T02:37:45Z WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605`: `2026-11-30T02:41:30Z WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786`: `2026-11-30T02:46:45Z WARN  parse   row=78 dropped: amount "2,017.48" is not a number`

2. **The rejecting rule.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   No comma is allowed anywhere, so `1,204.50` fails. Amounts are taken from `$4` at `lib/parse.awk:4` (`  id = $1; date = $2; amount = $4`). Only whitespace is stripped, at `lib/parse.awk:5` (`  gsub(/^[ \t]+|[ \t]+$/, "", amount)`). Nothing strips thousands separators.

3. **Run summary (end of log).**
   - `logs/ingest-2026-11-30.log:2768`: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   - `logs/ingest-2026-11-30.log:2770`: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   - 48685 read − 48266 counted = 419 dropped. This equals 45 parse WARNs + 374 dedupe WARNs.

4. **Parse drops are 45 in total.** Nine are the comma amounts above. The other 36 are `bad date ""` (empty date field), and there are also 9 `empty id` drops. Only the comma rows are confirmed to explain the gap. The 36 + 9 are not examined individually, because their amounts are not logged. The exact arithmetic match suggests they do not affect the bank gap.

5. **Dedupe drops are 374.** Each is `WARN  dedupe  id=TX-… dropped: duplicate id`, for example `logs/ingest-2026-11-30.log:16`. These match the README's description of bank mirror re-sends. They are not part of the gap, since the gap is fully explained without them.

6. **Other log noise, not linked to the totals.** There are repeated `ERROR cache   stale entry evicted key=batch-…` lines (e.g. line 19), repeated `ERROR upload  archive returned HTTP 503, will retry in 30s` lines (e.g. line 70), and one `WARN  mirror  timeout after 5000ms contacting mirror-2` (line 2409). None of these drop rows according to the log.

7. **Pipeline.** `bin/ingest.sh:11-15` runs `cat "$src"/*.csv | clean.awk | parse.awk 2>>log | dedupe.awk 2>>log | sum.awk > out/totals.txt`. `lib/sum.awk` sums `$3` with `FS=";"`, so it does no parsing of its own.

## Hypotheses

**H1 (strong, consistent with all evidence): comma thousands separators are rejected in `lib/parse.awk`.**
Fix: normalise the amount before validation, by removing commas, e.g. add `gsub(/,/, "", amount)` next to the existing gsub at `lib/parse.awk:5`. Keep the validation regex as is. Do not treat comma as a decimal separator: all nine samples use `,` for thousands and `.` for decimals.

Test: build a synthetic `batch-*.csv` (semicolon-separated, header `id;date;payee;amount`) containing `TX-1;2026-11-30;X;1,204.50` plus a few ordinary rows. Run `sh bin/ingest.sh <dir> <outdir>` before and after the fix, and check that `total` rises by 1204.50. The real batch files are gone, so this synthetic test is the only way to verify.

## Open questions

- The 36 `bad date ""` and 9 `empty id` rows are not examined. Their amounts are not logged, so I cannot say whether they are malformed rows that should be dropped or valid rows with a shifted column. The exact match with the bank gap suggests they are not part of the discrepancy, but this is inferred, not shown.
- Whether the bank's 1482913.27 includes any of the 374 dedupe-dropped rows. The arithmetic says no, but the bank statement itself was not provided.
- Whether the comma amounts could be a different locale (e.g. `1.204,50`). All nine logged values use `.` as decimal, so no.

## Where to look first

1. `lib/parse.awk:5` and `lib/parse.awk:14`: the normalisation and the validation rule. The fix goes here.
2. `logs/ingest-2026-11-30.log:2768-2770`: the summary and the row accounting.
3. `README.md:7-10`: the documented input format (semicolon-separated, unique ids). The comma-amount behaviour is not documented.

## Not examined

- The git history (only one commit, `c970d20 task t1_needle`, was in the status snapshot). Not needed for the cause.
- The HTTP 503 / archive upload path, the cache eviction errors, and the mirror timeout. They are not connected to row counting in the log.
- Whether `bin/ingest.sh` should fail loudly when parse drops occur. That is a design choice for the fixer, not a root cause.
- No tests exist in the repo; no test was run. I did not execute any script.
