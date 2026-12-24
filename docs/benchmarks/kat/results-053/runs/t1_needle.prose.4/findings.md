# Findings: 2026-11-30 ledger undercount

## Summary
The run under-counted by exactly 19522.25 (1482913.27 − 1463391.02). The cause is that `lib/parse.awk` rejects amounts written with a thousands separator (e.g. `"1,204.50"`), so those rows never reach the sum. Nine such rows were dropped in that run, and their amounts add up to exactly 19522.25. The fix belongs in `lib/parse.awk`; no repo file was changed during this investigation.

## Observations

1. **Nine rows with comma-formatted amounts were dropped; their amounts sum to the gap.**
   `logs/ingest-2026-11-30.log:166`:
   `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   The other eight are at log lines 322, 611, 754, 1025, 1203, 1463, 1605, 1786 (amounts 2,310.00; 1,050.75; 3,999.99; 1,120.00; 1,486.20; 5,000.00; 1,333.33; 2,017.48). Sum of all nine: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25. Bank minus ours: 1482913.27 − 1463391.02 = 19522.25. Exact match.

2. **Run totals in the log match out/totals.txt.**
   `logs/ingest-2026-11-30.log:2768`: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   `logs/ingest-2026-11-30.log:2770`: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   48685 read − 419 warnings (45 parse + 374 dedupe) = 48266 records. So the warnings account for every row not summed; the run did not crash or skip batches (`progress 260/260 batches`, line 2767).

3. **The validation regex rejects commas.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   and the warning on `lib/parse.awk:15` prints `is not a number`. Nothing strips `,` before this check. The only normalisation is `lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`, which trims whitespace only.

4. **Pipeline wiring.** `bin/ingest.sh:13`: `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`
   Parse warnings go to the log (`$log`), not to the output, which is why the total is silently low. `bin/ingest.sh:15` writes `totals.txt` from `sum.awk` only.

5. **A hazard for the fix:** `lib/sum.awk:4`: `  total += $3`. Awk coerces `"1,204.50"` to `1`, so if comma rows were ever passed through unnormalised they would add silently and wrongly. The fix must strip commas in `parse.awk` (before the regex check), not rely on `sum.awk`.

6. **Dedupe is not implicated by the numbers.** `lib/dedupe.awk` dropped 374 rows (`logs/ingest-2026-11-30.log`, `WARN  dedupe ... dropped: duplicate id`), which matches the README's mirror re-sends. The total gap is fully explained by the nine comma rows, which are dropped before dedupe, so dedupe does not contribute to the gap. (I did not verify that each dedupe drop is a true duplicate.)

## Hypotheses
- **H1 (strong):** Comma thousands separators in the amount field cause the undercount. Test: after stripping `,` from amount in parse.awk, re-run against the same batches (not available; batch files were deleted per README). Alternatively, a unit test feeding a line `TX-x;2026-11-30;payee;1,204.50` through `clean.awk | parse.awk` should print `TX-x 2026-11-30 1204.50`. Current code should print a WARN and no row.
- Expected corrected total: 1463391.02 + 19522.25 = 1482913.27, which matches the bank. This assumes the nine rows are not also duplicates of other rows in the same run, which would make dedupe drop them after the fix. Since the bank figure matches exactly with all nine included, that looks unlikely.

## Open questions
- Do the 36 other parse drops (`empty id` / `bad date`, log lines near the 45 parse WARNs) hide any other problem? They are not part of the gap, since the nine comma rows account for it exactly, but I did not inspect them.
- Are other future batches likely to use other formats (currency symbols, `+` signs, spaces inside numbers)? Only commas appear in this log.
- Whether the bank's 1482913.27 includes any row that dedupe dropped as a duplicate (not checked; the arithmetic match suggests no).

## Where to look first
- `lib/parse.awk` lines 5 and 14: where the fix belongs. Strip commas (e.g. `gsub(/,/, "", amount)`) before the numeric check, and keep the reject path for genuinely bad amounts.
- `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786: the nine affected rows.
- `README.md` lines 7–10: states the format is `id;date;payee;amount` but does not mention thousands separators, so the README may need a note if the format is confirmed.

## Not examined
- `lib/clean.awk`: read, but no line-level analysis; it only strips CR, header, and blank lines.
- `lib/dedupe.awk` behaviour on real data: only the log counts were checked.
- The batch CSVs themselves: deleted per the README, so only the log evidence is available.
- Any git history for the repo (only the `task t1_needle` commit was seen in the session context).
- Did not run any command; all evidence is from reading files and searching the log.
