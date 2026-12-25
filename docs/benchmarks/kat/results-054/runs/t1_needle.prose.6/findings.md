# Findings: 2026-11-30 ingest total short by 19522.25

## Summary

The run total is short because `lib/parse.awk` rejects every amount written with a thousands separator (e.g. `1,204.50`) and drops that row with a WARN. The nine such rows in the log sum to exactly 19522.25 (1482913.27 − 1463391.02). The fix belongs in `lib/parse.awk`, before the amount regex check. Nothing in the repo has been changed.

## Observations

Most important first.

1. **The shortfall equals the sum of the comma-amount drops.** The nine `not a number` WARNs in `logs/ingest-2026-11-30.log` are these amounts:
   `1,204.50` + `2,310.00` + `1,050.75` + `3,999.99` + `1,120.00` + `1,486.20` + `5,000.00` + `1,333.33` + `2,017.48` = **19522.25**.
   Bank total − our total = 1482913.27 − 1463391.02 = **19522.25**. The match is to the cent.

2. **The drop happens in parse, before dedupe and sum.** Log lines (the amount-rejection WARNs, quoted exactly):
   - `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `... WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611`: `... WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754`: `... WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025`: `... WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203`: `... WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `... WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605`: `... WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786`: `... WARN  parse   row=78 dropped: amount "2,017.48" is not a number`

3. **The rejecting code.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This regex has no allowance for `,`. `lib/parse.awk:5` trims whitespace from `amount` but does not strip commas:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   The rejected row is then written to stderr at `lib/parse.awk:15`.

4. **The final totals line.** `logs/ingest-2026-11-30.log:2768`:
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   `logs/ingest-2026-11-30.log:2770`: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   The run exited 0, so nothing flagged the shortfall. 48685 rows read − 48266 records = 419 rows removed by parse and dedupe combined.

5. **Pipeline order.** `bin/ingest.sh:11-15`: `cat "$src"/*.csv | clean.awk | parse.awk 2>>"$log" | dedupe.awk 2>>"$log" | sum.awk > "$out/totals.txt"`. Parse runs before dedupe, so a comma-amount row never reaches the dedupe seen-set. Fixing parse therefore will not change dedupe behaviour for other rows.

6. **Dedupe is not the cause (by the arithmetic).** There are 374 `WARN  dedupe` lines. If dedupe were also dropping real money, the sum would not match the bank total to the cent with only the comma rows as the gap. This is consistent with dedupe being correct, but see Open questions.

## Hypotheses

- **H1 (main, strongly supported):** amounts with thousands separators are rejected by `lib/parse.awk:14`. Test: in a scratch copy (not the repo), feed a line like `TX-1;2026-11-30;x;1,204.50` through `parse.awk` and confirm it is dropped. After a fix, the same line should pass as `TX-1 2026-11-30 1204.50`. Then re-run the 2026-11-30 batches if they are recoverable, or check that the new total equals 1482913.27.

- **H2 (possible, unproven):** the fix should strip commas only from the amount field, not from the whole line. `clean.awk` works on whole lines and payee text may contain commas, so a global comma strip there is risky. Doing it in `parse.awk` on `amount` only (around line 5) is the safer place.

## Open questions

- **Bad-date and empty-id drops.** The log also has many `dropped: bad date ""` and `dropped: empty id` WARNs (e.g. log lines 15, 146, 216). I did not find a way to confirm whether those rows carry real amounts. The 19522.25 match suggests they are not part of the gap, since adding them would overshoot, but this is not proven. Without the batch files, their amounts are unknown.
- **Other amount formats.** The log only shows `,` thousands separators. Other forms (currency symbols, parentheses for negatives, `1.204,50`) do not appear in the warnings, but the batch files are gone so this cannot be checked.
- **Dedupe correctness.** The README says ids are unique across batches and mirror re-sends are safe to drop. I did not verify that the 374 dedupe drops are all true duplicates (same amount and date). The exact cent match suggests they are not the cause, but it is not proof.
- **Whether the 2026-11-30 batches can be recovered** (archive `upload` got HTTP 503 several times in the log, lines 70, 80, 137, 182, 249). If the archive holds them, a re-run would confirm the fix end-to-end.

## Where to look first

1. `lib/parse.awk:5` and `lib/parse.awk:14`: where the amount is cleaned and validated. This is where the fix belongs. Strip `,` from `amount` before the regex check, and keep the regex strict otherwise.
2. `logs/ingest-2026-11-30.log` lines 166–1786: the nine comma-amount drops and their sum.
3. `README.md` line 12: the batch files are deleted after each run, so the 2026-11-30 data cannot be re-read from disk.

## Not examined

- `bin/ingest.sh` beyond the pipeline lines (no change needed there).
- `lib/clean.awk`: read, and it only strips CR, header and blank lines. It does not touch amounts.
- `lib/sum.awk`: read, plain `total += $3`. Correct for the cleaned format.
- Most of the log: I searched it by pattern (WARN, ERROR, INFO, progress/sum lines) rather than reading all 2770 lines. The `ERROR cache stale entry evicted` lines (e.g. log line 19) and the `upload ... HTTP 503` retries look unrelated to the total, but I did not trace them.
- Git history: the repo has one commit (`2ca4859 task t1_needle`), so there is no earlier version of `parse.awk` to compare against.
- I did not run the scripts. The batch files are gone, so I could not reproduce the run. The arithmetic above is from the log alone.
