# Findings: 2026-11-30 ledger undercount

## Summary
The run undercounted by exactly 19522.25 (bank 1482913.27 minus our 1463391.02). The cause is that `lib/parse.awk` rejects amounts written with a thousands separator (e.g. `1,204.50`) as "not a number" and drops those rows. Nine such rows sum to exactly 19522.25. The fix belongs in `lib/parse.awk`, not in `sum.awk` or `dedupe.awk`.

## Observations (most important first)

1. **The validation regex rejects commas.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The only cleaning of the amount is `lib/parse.awk:5`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   Nothing removes commas, so `1,204.50` fails the regex and is dropped.

2. **Nine rows were dropped for thousands separators, in the log.** `logs/ingest-2026-11-30.log`:
   - line 166: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `... row=40 dropped: amount "2,310.00" is not a number`
   - line 611: `... row=64 dropped: amount "1,050.75" is not a number`
   - line 754: `... row=80 dropped: amount "3,999.99" is not a number`
   - line 1025: `... row=92 dropped: amount "1,120.00" is not a number`
   - line 1203: `... row=101 dropped: amount "1,486.20" is not a number`
   - line 1463: `... row=104 dropped: amount "5,000.00" is not a number`
   - line 1605: `... row=55 dropped: amount "1,333.33" is not a number`
   - line 1786: `... row=78 dropped: amount "2,017.48" is not a number`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**, which equals the reported gap (1482913.27 - 1463391.02 = 19522.25) to the cent.

3. **Row counts reconcile.** `logs/ingest-2026-11-30.log:2770`:
   `INFO  done    exit=0 rows_read=48685`
   `logs/ingest-2026-11-30.log:2768`:
   `INFO  sum     total=1463391.02 records=48266`
   48685 - 48266 = 419 dropped rows. The log has 410 `bad date` / `empty id` / `duplicate id` lines plus the 9 comma rows above = 419. So every dropped row is accounted for by these three causes.

4. **Other drops are not part of the gap.** The log also has `bad date ""` (parse.awk:10-12) and `empty id` (parse.awk:6-8) drops, and `dedupe` drops `duplicate id` (dedupe.awk:5-8). None of these changes the 19522.25 figure, so they are not the cause. Example: `logs/ingest-2026-11-30.log:15`: `WARN  parse   row=107 dropped: bad date ""`.

5. **Noise in the log that does not affect totals.** Lines 19, 30, 49, 59, 128: `ERROR cache   stale entry evicted key=batch-000N`. Lines 36, 77, 134: `WARN  mirror  timeout after 5000ms ... retrying`. Lines 70, 80, 137: `ERROR upload  archive returned HTTP 503, will retry in 30s`. These look unrelated to the amount difference. The `upload` error may explain why the batch files were lost, but that is not established.

## Hypotheses
- **Main (strongly supported):** comma-thousands amounts are dropped by parse.awk:14. The 19522.25 match is exact, which is strong evidence.
- **Fix to test:** strip commas from the amount before validation, e.g. add `gsub(/,/, "", amount)` next to parse.awk:5 (or fold it into that gsub). Then the amount regex at parse.awk:14 still guards against bad values. Test by running `sh bin/ingest.sh <dir> <out>` on a small CSV containing `1,204.50`, and confirm the output total includes it. Check that `id;date;amount` output lines are unchanged for normal rows.
- **Possible side effect to check:** a comma could also be a decimal separator in some rows (e.g. `1204,50`). Stripping commas would turn that into `120450`. None of the 9 logged rows show this, but the fix should be checked against the full input if it is available.

## Open questions
- Are the batch files truly gone? The README says they are deleted after each run, so the fix can only be verified on synthetic input, not replayed on 2026-11-30.
- Are the `bad date ""` and `empty id` rows real transactions? They are excluded from our total and the gap does not include them, so they probably do not belong in the bank total. This was not verified against the bank statement.
- Did the bank count the comma rows the same way (i.e., are the 9 rows the full set)? The exact match suggests yes.

## Where to look first
- `lib/parse.awk` lines 5 and 14: where the amount is cleaned and validated. The fix goes here.
- `logs/ingest-2026-11-30.log` lines 166-1786 (the nine `is not a number` lines): evidence for the cause.
- `logs/ingest-2026-11-30.log` lines 2768-2770: the run totals and row counts.
- `bin/ingest.sh` lines 11-15: the pipeline order (clean -> parse -> dedupe -> sum). The fix does not need changes here.

## Not examined
- `lib/sum.awk`: it sums `$3` with no validation, which is fine for values that reach it. Not changed.
- `lib/dedupe.awk`: its duplicate drops are expected per the README, and they do not account for the gap.
- `lib/clean.awk`: it only strips CRs, headers and blank lines. Not implicated.
- Most of the log: I counted and sampled the WARN/ERROR/INFO lines by pattern and did not read it line by line. The 2770-line log is larger than what I read, so a rare different cause would not show up here, although the exact 19522.25 match makes that unlikely.
- Git history: `git log` has one commit (`5fc328c task t1_needle`), so there is no history to check for when the regex changed.
