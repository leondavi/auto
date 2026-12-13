# Findings: 2026-11-30 ledger undercount

## Summary

The run total is short by exactly 19522.25, which equals the sum of the nine amounts that `lib/parse.awk` rejected because they contain a thousands separator comma (for example `"1,204.50"`). The validation regex does not accept commas, so those rows were dropped before summing. The fix belongs in `lib/parse.awk`, not in `sum.awk` or `dedupe.awk`. No repository files were changed.

## Observations

1. **Gap reconciles exactly.** Bank total minus our total: 1482913.27 - 1463391.02 = 19522.25. Nine rejected comma amounts (log lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786) sum to 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25. Exact match to the cent.

2. **Log lines showing the drops** (`logs/ingest-2026-11-30.log`), all WARN from parse:
   - line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `2026-11-30T02:08:42Z WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - line 611: `2026-11-30T02:15:51Z WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - line 754: `2026-11-30T02:19:17Z WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - line 1025: `2026-11-30T02:26:30Z WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - line 1203: `2026-11-30T02:31:12Z WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - line 1463: `2026-11-30T02:37:45Z WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - line 1605: `2026-11-30T02:41:30Z WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - line 1786: `2026-11-30T02:46:45Z WARN  parse   row=78 dropped: amount "2,017.48" is not a number`

3. **The bug, `lib/parse.awk:14`:**
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The amount is trimmed of spaces and tabs at line 5 (`  gsub(/^[ \t]+|[ \t]+$/, "", amount)`), but commas are never removed, so `1,204.50` fails the digits-only pattern. The warning on line 15 (`print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`) confirms it is this branch.

4. **Final totals line** (`logs/ingest-2026-11-30.log:2768`):
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   Line 2770: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`. The run exited 0, so nothing flagged it as an error.

5. **Pipeline wiring, `bin/ingest.sh:11-15`:** `cat "$src"/*.csv | awk clean.awk | awk parse.awk 2>>log | awk dedupe.awk 2>>log | awk sum.awk > out/totals.txt`. Parse is the only stage that rejects amounts. `sum.awk` (`total += $3`) is correct for clean numeric input.

6. **Other drops, not related to the gap:** bad date `""` (lines 15, 146, 157, 480, 503), empty id (lines 216, 386), and dedupe duplicates (about 390 lines). These don't account for the gap, and the totals reconcile without them.

7. **Other ERROR lines, not related to the total:** `cache stale entry evicted` and `upload archive returned HTTP 503`. The 503s appear after parse, so they should not affect the sum (see Not examined).

## Hypotheses

- **Primary (strongly supported by the arithmetic):** the parse validation rejects thousands-separated amounts. Fix: strip commas from `amount` before the regex check, for example in `lib/parse.awk` after line 5: `gsub(/,/, "", amount)`. Test: write a small CSV with `1,204.50` and a plain `1204.50`, run `sh bin/ingest.sh <dir> <out>`, and confirm the total includes both. Also check the `records` count rises by one per comma row.
- To check against the log: after the fix, the nine comma rows should each now count. If the replay total for 2026-11-30 is re-derived from the logged amounts, it should be 1482913.27.

## Open questions

- The batch CSVs are deleted, so I could not check the raw files. Whether the comma amounts were quoted or unquoted in the source CSV is unknown. The log shows them without quotes around the field, and the trailing `"` in the warning is added by awk, not the source.
- Do any other formats exist, such as European decimal commas (`1.204,50`) or a leading `+`, that the same regex would reject silently? The log shows only the nine comma cases, so none appeared on 2026-11-30, but the fix should be checked against those.
- Are the dedupe drops (by id) all true mirror duplicates? The gap is fully explained without questioning them, so this is probably fine, but it was not verified against the batch data.

## Where to look first

1. `lib/parse.awk:14` (and line 5 for trimming). This is where the fix belongs.
2. `logs/ingest-2026-11-30.log` lines 166 through 1786 (the nine WARN lines) and line 2768 (the totals).
3. `README.md` says amounts are cleaned, parsed and validated; it does not specify the number format, so the expected format is not documented.

## Not examined

- The other ~2,700 log lines beyond the grep hits. I searched for ERROR, the drop reasons, progress, and sum lines. The cache-miss and GC lines are noise for this question.
- The upload 503 retries (lines 70, 80, and others). They happen after parse and sum, so they should not change `totals.txt`, but I did not confirm the retry flow.
- `lib/clean.awk`, `lib/dedupe.awk`, `lib/sum.awk`: read, but not tested. Clean only strips CR and blank/header lines and looks fine. Dedupe and sum look correct.
- git history of `lib/parse.awk`: not checked, so I don't know when the regex was introduced.
- I did not run the pipeline. The batch input is gone, and the task was investigation only.
