# Findings: 2026-11-30 ingest total short by 19522.25

## Summary

The likely cause is that `lib/parse.awk` rejects amounts written with a thousands separator (for example `1,204.50`) as "not a number", so those rows never reach the sum. The nine rejected comma-formatted amounts in the log add up to exactly 19522.25, which is the gap between the bank (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`, not in `sum.awk`. No file in the repo was changed.

## Observations

1. **The gap is exactly the nine comma-formatted amounts.** Each is logged as a parse drop. Their sum is 19522.25, and 1482913.27 − 1463391.02 = 19522.25.
   - `logs/ingest-2026-11-30.log:166` `WARN parse row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322` `amount "2,310.00"`
   - `logs/ingest-2026-11-30.log:611` `amount "1,050.75"`
   - `logs/ingest-2026-11-30.log:754` `amount "3,999.99"`
   - `logs/ingest-2026-11-30.log:1025` `amount "1,120.00"`
   - `logs/ingest-2026-11-30.log:1203` `amount "1,486.20"`
   - `logs/ingest-2026-11-30.log:1463` `amount "5,000.00"`
   - `logs/ingest-2026-11-30.log:1605` `amount "1,333.33"`
   - `logs/ingest-2026-11-30.log:1786` `amount "2,017.48"`

2. **The validation regex that rejects them** is `lib/parse.awk:14`:
   `if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   It has no allowance for `,` thousands separators. Line 5 only trims spaces and tabs (`gsub(/^[ \t]+|[ \t]+$/, "", amount)`), so nothing strips the commas. Line 15 then logs and drops the row: `print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`.

3. **Row accounting balances.** The log's `done ... rows_read=48685` equals accepted 48266 plus dropped 419. The 419 drops are 29 bad-date, 7 empty-id, 9 amount, and 374 duplicate-id. Totals per reason: `grep -c 'bad date'` = 29, `grep -c 'empty id'` = 7, `grep -c 'is not a number'` = 9, `grep -c 'duplicate id'` = 374.
   - `logs/ingest-2026-11-30.log:2768` `INFO sum total=1463391.02 records=48266`
   - `logs/ingest-2026-11-30.log:2770` `INFO done exit=0 rows_read=48685`

4. **Bad-date and empty-id drops don't explain the gap.** Those 36 rows are dropped (`lib/parse.awk:6-13`). If the bank counted them, the gap would be larger than the comma amounts, but the comma amounts alone match the difference exactly. The bank total is consistent with those 36 rows being excluded.

5. **Duplicate drops are a possible but unverified risk.** `lib/dedupe.awk:5` is `if (seen[id]++) {`. That drops every repeat of an id after the first, across all batches. The README (`README.md:8-10`) says duplicates are mirror re-sends and "Transaction ids are unique across all batches." The 374 duplicate drops are not logged with amounts, so their total can't be checked. The exact match with the nine comma rows suggests they are correctly excluded, but that is an inference.

6. **The log doesn't match the repo's scripts.** `lib/sum.awk:8-9` prints `total %.2f` and `records %d`, but the log has `sum     total=... records=...`. The `done` and `upload ... archived` lines are not produced by anything in this repo (`bin/ingest.sh` only writes `out/totals.txt`). The log was probably written by a different wrapper or version. `README.md:12` says batch files are deleted after each run.

7. **Unrelated noise.** The log has many `ERROR cache stale entry evicted`, `WARN mirror timeout`, and `ERROR upload archive returned HTTP 503` lines. None of them is in the repo's code path. They don't match the gap and look like retries/noise. Not explored in depth.

## Hypotheses

- **H1 (strong, consistent with all evidence):** comma thousands-separated amounts are dropped at `lib/parse.awk:14`. Test: feed a small CSV containing `1,204.50` through `sh bin/ingest.sh <dir> <outdir>` and check that the total includes it after the fix. Also check that `out/totals.txt` for the fixed code, given the nine comma rows, moves toward 1482913.27 (the batch files are gone, so the fixture must be rebuilt from the README's format).
- **H2 (weaker):** dedupe drops legitimate rows that share an id. This doesn't match the exact figure, so it's unlikely to be the main cause. To check, the duplicate amounts would have to be known, and they aren't logged.

## Open questions

- Does the fix need to handle other formats, such as `1.204,50` (European), currency symbols, or a leading `+`? The log shows only the nine `d,ddd.dd` cases; none of the rejected amounts used another format. Only the comma-thousands case appears in this log.
- Should the nine rows be `1,204.50` → 1204.50? The sum matches only if they are counted as positive amounts. The log doesn't say whether any are negative (the regex allows `-`). The comma amounts shown are all positive.
- The log doesn't contain amounts for the 374 duplicate rows or the 36 bad-date/empty-id rows, so they can't be confirmed as correctly excluded.
- Which code produced the `sum total=... records=...` and `done ... rows_read=...` lines is unknown.

## Where to look first

1. `lib/parse.awk:14`, the amount validation regex. It needs to accept thousands separators, or strip commas before validating (for example, `gsub(/,/, "", amount)` before line 14). The fix should keep rejecting truly malformed values.
2. `lib/parse.awk:5`, where the amount is trimmed. Normalizing commas here is the natural place.
3. `lib/sum.awk:4` (`total += $3`). Adding a comma-containing amount in awk gives the wrong number, so a fix that only changes the regex and not the value would be wrong. Amounts must be stripped of commas before the sum.
4. `README.md`. The format spec says the amount column is only described as "amount", so the thousands-separator format isn't documented. Consider documenting it.

## Not examined

- Batch CSV contents: they were deleted (`README.md:12`), so the input can't be inspected. Only the log's warnings were used.
- `out/` and `logs/` run history beyond the single 2026-11-30 log. No other logs were read.
- The 374 duplicate rows: no amounts are logged, so they were not verified.
- The cache, mirror and upload retries in the log. They look unrelated to totals but were not traced.
- No code was run. The repo has no test suite (only `bin/`, `lib/`, `logs/`, `README.md`). A repro would need a hand-made fixture.
