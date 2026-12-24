# Findings: ledger total short by 19522.25 on 2026-11-30

## Summary

The shortfall is caused by `lib/parse.awk` rejecting amounts written with a thousands separator (e.g. `1,204.50`). The regex at `lib/parse.awk:14` does not allow commas, so those rows are dropped with a WARN. The nine such drops in the log sum to exactly the gap (1482913.27 - 1463391.02 = 19522.25). The fix belongs in `lib/parse.awk`, not in `dedupe.awk` or `sum.awk`.

## Observations

1. **The gap equals the nine comma-amount drops, to the cent.** The log has exactly nine `is not a number` WARNs (grep count 9). Their amounts:

   | log line | amount | 
   |---|---|
   | 166 | 1,204.50 |
   | 322 | 2,310.00 |
   | 611 | 1,050.75 |
   | 754 | 3,999.99 |
   | 1025 | 1,120.00 |
   | 1203 | 1,486.20 |
   | 1463 | 5,000.00 |
   | 1605 | 1,333.33 |
   | 1786 | 2,017.48 |

   Sum = 19522.25 = the reported gap. Example line, quoted exactly:
   `logs/ingest-2026-11-30.log:166:2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`

2. **The rejecting regex.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This allows digits and a dot only, so `1,204.50` fails. The warning is at `lib/parse.awk:15`:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`

3. **Amount is only trimmed of spaces/tabs, not commas.** `lib/parse.awk:4-5`:
   `  id = $1; date = $2; amount = $4`
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   Nothing removes thousands commas before the check on line 14.

4. **The pipeline stage order.** `bin/ingest.sh:11-15` runs clean -> parse -> dedupe -> sum, so parse is where the rows vanish. `bin/ingest.sh:13`:
   `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`
   Parse warnings go to `$log`, so the drops appear in the log but produce no error exit.

5. **Summing is correct.** `lib/sum.awk:4`: `  total += $3`. It adds whatever parse emits; it does not drop anything itself. The bug is upstream.

6. **Other drop categories are present but do not explain the gap.** The log also has ~36 `bad date ""` WARNs (parse) and several `empty id` WARNs, plus 374 dedupe WARNs (`WARN  dedupe  id=... dropped: duplicate id`). Since the nine comma amounts alone match the gap exactly, these are presumed not to have contributed to the shortfall. This is inferred from the exact sum, not checked row by row.

7. **The log does not match `bin/ingest.sh` exactly.** Lines such as `INFO  fetch   batch=0001 file=batch-0001.csv bytes=8981`, `INFO  parse   batch=0001 accepted=213 dropped=0`, and `ERROR cache   stale entry evicted` are not emitted by any script in this repo. The log came from a wrapper or an older version. Treat the log's format as the production format, and note that the repo's `ingest.sh` does not write the `accepted=/dropped=` summary.

## Hypotheses

- **H1 (primary, strongly supported):** Amounts with thousands separators are rejected by `lib/parse.awk:14` and silently lost. Fix: strip commas from `amount` before validation, e.g. add `gsub(/,/, "", amount)` after the trim on `lib/parse.awk:5`. Also consider accepting the form only when commas are in valid thousands groups, but a plain strip is enough for the dot-decimal format seen here.
  - **Test:** feed a small CSV with `id;date;payee;amount` rows containing `1,204.50` and `-12` through `sh bin/ingest.sh <dir> <out>` and confirm the comma row is counted. Expected: total includes 1204.50. The original batch files are gone, so this must be a synthetic test.

## Open questions

- Do any of the ~36 `bad date ""` rows carry an amount that should be counted? The exact match with the comma amounts suggests not, but the log does not show the rows' contents. Check whether the empty date is caused by a column shift (e.g. a separator inside a field).
- Is `,` ever a decimal separator in these bank files (European style, `1.204,50`)? The logged examples all use dot decimals, so the fix assumes that.
- Do the 374 dedupe drops include any row whose amount differs from the kept row? Dedupe keys on id only (`lib/dedupe.awk:4`, `id = $1`), so a mirror re-send with a different amount would be dropped silently. The exact total match suggests this is not the cause here, but it is not verified.
- The log does not contain the final `total` or `records` line, so the run's own printed total is not confirmed in the log.

## Where to look first

1. `lib/parse.awk` lines 4-5 and 14-15: the amount handling and the rejecting regex. This is the fix location.
2. `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786: the nine comma-amount drops that sum to the gap.
3. `README.md` line 10: says "Transaction ids are unique across all batches", which is the assumption dedupe relies on. Worth a sanity check, but not the cause here.

## Not examined

- **Batch files:** deleted per `README.md:12`, so the raw rows were not available to check.
- **Cache and upload errors:** `ERROR cache stale entry evicted` (89 cache/upload ERROR lines combined) and `ERROR upload archive returned HTTP 503`. They are not in the repo's scripts and do not affect the arithmetic, but I did not check whether they cause re-processing.
- **`lib/clean.awk`:** read in full; it only strips `\r`, headers, and blank lines. It is not implicated.
- **Full 2,500-line log:** searched by pattern rather than read end to end. The ~2,500 lines are mostly per-batch fetch/parse lines.
- **No tests or reproduction run:** the repo has no test suite, and I was limited to read-only inspection, so the fix is not verified by execution.
