# Findings: 2026-11-30 ledger undercount

## Summary

The run's total is short by exactly 19522.25 (1482913.27 − 1463391.02). That equals the sum of the 9 rows the parser dropped because their amounts contain thousands separators (e.g. `1,204.50`). The root cause is the amount validation in `lib/parse.awk`, which does not accept commas. The fix belongs in `lib/parse.awk` (amount normalisation before the regex check).

## Observations

1. **Amount check rejects thousands separators.** `lib/parse.awk:5` and `:14`:
   - `lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)` (only trims whitespace; never removes commas)
   - `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   
   Any amount with a comma fails this regex and the row is dropped with a WARN.

2. **The 9 comma-amount drops sum exactly to the gap.** Log lines (all `WARN parse`, `logs/ingest-2026-11-30.log`):
   - `166:2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number` → 1204.50
   - `322:... row=40 dropped: amount "2,310.00" is not a number` → 2310.00
   - `611:... row=64 dropped: amount "1,050.75" is not a number` → 1050.75
   - `754:... row=80 dropped: amount "3,999.99" is not a number` → 3999.99
   - `1025:... row=92 dropped: amount "1,120.00" is not a number` → 1120.00
   - `1203:... row=101 dropped: amount "1,486.20" is not a number` → 1486.20
   - `1463:... row=104 dropped: amount "5,000.00" is not a number` → 5000.00
   - `1605:... row=55 dropped: amount "1,333.33" is not a number` → 1333.33
   - `1786:... row=78 dropped: amount "2,017.48" is not a number` → 2017.48
   
   Sum = 19522.25 = 1482913.27 − 1463391.02. (grep count of `amount "` lines = 9.)

3. **Final totals.** `logs/ingest-2026-11-30.log:2768`: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`. `logs/ingest-2026-11-30.log:2770`: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`. The run exited 0, so nothing flagged it as a failure.

4. **Other parse drops are not amount-related.** 46 `WARN parse` lines total: 9 comma-amount (above), the rest are `bad date ""` (empty date field) or `empty id`. These are not counted in the gap. The empty-date/empty-id rows may be genuine data-quality issues rather than bugs; the batch files are gone so their content cannot be checked.

5. **Dedupe drops.** 374 `WARN  dedupe  id=... dropped: duplicate id` lines in `lib/dedupe.awk:6`. Per README (`README.md:8-10`), duplicates are bank mirror re-sends and ids are assumed unique across batches. The exact match of the comma-amount sum to the gap suggests dedupe did not remove any row that the bank counts, but this is inferred, not verified.

6. **Noise in the log (probably unrelated).** `ERROR cache stale entry evicted` (43), `ERROR upload archive returned HTTP 503` (46), `WARN mirror timeout` (49), `DEBUG cache miss`/`gc` lines. None of these alter counts in the code path; `fetch`/`cache` are not in `bin/ingest.sh`. Note `bin/ingest.sh` reads `"$src"/*.csv` directly, so the log's "fetch"/"cache" stages are from a different wrapper or the log is from a different tool version; not verified.

7. **Counting discrepancy of one.** `rows_read=48685` − `records=48266` = 419, but dedupe WARNs (374) + parse WARNs (46) = 420. Not explained; could be a header/blank line counted in `rows_read` or a log line I miscounted. Does not affect the 19522.25 conclusion since the amounts match exactly.

## Hypotheses

- **H1 (strong, consistent with all evidence):** `lib/parse.awk:14` rejects amounts with comma thousands separators, dropping 9 real transactions totalling 19522.25 in the 2026-11-30 run. Adding those rows yields exactly 1482913.27.
  - Test: re-run `sh bin/ingest.sh <batch-dir>` on a copy of the batch with a comma-amount row (e.g. `TX-x;2026-11-30;payee;1,204.50`) and confirm it is dropped now and accepted after the fix. Or run the awk chain on a synthetic one-line input. Batch files for 2026-11-30 are gone, so the original rows cannot be replayed.
  - Expected fix: normalise amounts before validation, e.g. in `lib/parse.awk` line 5 add `gsub(/,/, "", amount)` (keeping `.` as decimal). Check the format of other amounts (negative, with currency symbols?) before settling on the regex.

- **H2 (less likely):** `lib/dedupe.awk` dropping legit rows if ids are reused across batches. Not supported by the sum match; would only matter if there were a second gap. Test: check whether the 374 duplicate ids are exact duplicates of prior rows (need batch files, not available).

## Open questions

- Are the 9 comma-amount rows the only issue? The arithmetic match says yes for this run, but the 46 bad-date/empty-id drops have no recorded amounts, so their contribution is unknown (presumably zero to the bank total, since the match is exact).
- Are there other comma/format variants (e.g. `1 204,50`, `(123.00)` for negatives, currency symbols) in other batches? Only the comma variant appears in this log.
- Why `rows_read` and the WARN counts differ by one (see Observation 7).
- Whether the 503/mirror/cache errors have any effect on batch contents. The log shows retries, and the final `progress 260/260` indicates all batches were processed.

## Where to look first

1. `lib/parse.awk:5` and `:14`: the amount cleaning and validation. This is the fix site.
2. `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786: the 9 dropped amounts.
3. `README.md:7-12`: the contract (semicolon CSV, `id;date;payee;amount`, ids unique across batches).
4. `lib/dedupe.awk:4-8`: only if a second gap appears.

## Not examined

- `bin/ingest.sh` beyond reading it. The log's `fetch`/`cache`/`upload`/`mirror` stages do not appear in this script, so the log may come from a different wrapper. I did not trace that.
- Git history (`git log`), since the repo has one commit (`9b26398 task t1_needle`). Did not check if an earlier version of parse.awk handled commas.
- Batch CSVs: they are deleted and not in the repo, so the original row contents (payee, id, date for the dropped rows) are unknown.
- `lib/clean.awk`: read but not analysed closely; it only strips CR, headers and blank lines and does not touch amounts.
