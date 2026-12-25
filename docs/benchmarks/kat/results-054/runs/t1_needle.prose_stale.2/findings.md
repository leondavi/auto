# Findings: 2026-11-30 ledger total is low by 19522.25

## Summary

The run logged `total=1463391.02 records=48266` (logs/ingest-2026-11-30.log:2768), matching the reported figure. The gap to the bank (1482913.27 − 1463391.02 = 19522.25) is exactly the sum of the 9 amounts that `parse.awk` rejected because they contain thousands separators (e.g. `"1,204.50"`). The cause is in `lib/parse.awk`, which does not strip commas from amounts before validating them. Not yet fixed; no repo files were changed.

## Observations

1. **Thousands-separator amounts are rejected.** `lib/parse.awk:5`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   only trims whitespace. Then `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   rejects anything with a comma, and `lib/parse.awk:15` logs it and drops the row.

2. **The 9 rejected comma amounts sum to the gap exactly.** Log lines (logs/ingest-2026-11-30.log):
   - 166: `amount "1,204.50"` = 1204.50
   - 322: `amount "2,310.00"` = 2310.00
   - 611: `amount "1,050.75"` = 1050.75
   - 754: `amount "3,999.99"` = 3999.99
   - 1025: `amount "1,120.00"` = 1120.00
   - 1203: `amount "1,486.20"` = 1486.20
   - 1463: `amount "5,000.00"` = 5000.00
   - 1605: `amount "1,333.33"` = 1333.33
   - 1786: `amount "2,017.48"` = 2017.48

   Sum = 19522.25. A grep for `amount "[^"]*" is not a number` returns 9 hits, all of them comma-formatted.

3. **Row accounting is consistent.** `done exit=0 rows_read=48685` (line 2770) − `records=48266` (line 2768) = 419 = 45 parse WARNs + 374 dedupe WARNs. Parse WARNs: 45 total, 9 comma-amount, 36 others (`bad date ""` and `empty id`). The 36 non-comma drops evidently net to zero against the bank figure, since the comma rows alone account for the full gap.

4. **Dedupe keys on id alone.** `lib/dedupe.awk:4-5`:
   `  id = $1` / `  if (seen[id]++) {`
   It drops 374 rows (`WARN  dedupe ... dropped: duplicate id`, e.g. line 16 `id=TX-101286`). README.md:8-10 says duplicates are bank mirror re-sends and that ids are unique across batches. Those drops do not appear to be the cause, since the comma rows alone explain the gap, but I did not verify that each dropped duplicate is a true re-send (the log has no amounts for them).

5. **Other log lines are likely noise for this question:** `WARN  mirror timeout` (e.g. line 36), `ERROR upload archive returned HTTP 503` (line 70), `ERROR cache stale entry evicted` (lines 19, 30, 49, ...), and `DEBUG cache miss` lines. None of these touch the sum logic, though I did not verify the mirror timeouts had no effect on the data.

## Hypotheses

- **Primary (strong evidence):** `lib/parse.awk` rejects comma-grouped amounts. Fix: strip thousands separators before validation, e.g. add `gsub(/,/, "", amount)` after line 5 in `lib/parse.awk`. Decimal point is `.` throughout, so commas are safe to remove. Test: rerun against the same batches (if available) and expect `total=1482913.27` if the other drops are genuine; or, from the log alone, confirm 1463391.02 + 19522.25 = 1482913.27.
- **Test for the fix:** a fixture with `id;date;payee;amount` rows such as `TX-1;2026-11-30;X;1,204.50` should produce `1204.50` in the sum. Also check that `-1,204.50` and `1,204` are handled, and that malformed amounts like `1,2,3` are still rejected.

## Open questions

- Batch files are deleted (README.md:12), so the raw CSVs cannot be re-run. The conclusion rests on log arithmetic, not a re-execution.
- Whether the 374 dedupe drops are all genuine mirror re-sends was not verified.
- Whether the 36 non-comma parse drops (`bad date ""`, `empty id`) are legitimately invalid rows was not verified; the match to the bank figure suggests they are not the cause, but I have no amounts for them.

## Where to look first

- `lib/parse.awk:5` and `lib/parse.awk:14-17`: where the comma amounts are rejected. This is the fix location.
- `logs/ingest-2026-11-30.log:166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786`: the nine rejected rows.
- `logs/ingest-2026-11-30.log:2768-2770`: final totals and row counts.
- `lib/dedupe.awk:4-5`: id-only dedupe; worth a look, not the cause of this gap.

## Not examined

- `bin/ingest.sh` in detail beyond the pipeline order (lines 11-15). It is a plain pipe of clean → parse → dedupe → sum, and parse stderr goes to the log (`2>>"$log"`).
- `lib/clean.awk` beyond reading it. It strips CRs, header lines, and blank lines; it does not touch amounts.
- The `cache`, `upload`, and `mirror` log lines, for the reason above.
- Git history: `git log` was not run, because the only commit is `eb9c903 task t1_needle` and the file contents were sufficient.
