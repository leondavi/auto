# Findings

**Summary:** Cause found and checked against the log. `lib/parse.awk` drops every amount that has a thousands separator (e.g. `1,204.50`). 9 such rows were dropped, and their amounts sum to exactly the 19522.25 gap (1482913.27 − 1463391.02).

## Observations
1. `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The regex accepts only plain digits with an optional decimal part. `1,204.50` fails it.
   - `lib/parse.awk:15`: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number"`
   - `lib/parse.awk:16`: `    next`. The row is skipped, so its money never reaches the sum.
2. The log has exactly 9 "is not a number" WARNs. Every one is a comma-grouped amount:
   - `logs/ingest-2026-11-30.log`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `2026-11-30T02:08:42Z WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - `2026-11-30T02:15:51Z WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - `2026-11-30T02:19:17Z WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - `2026-11-30T02:26:30Z WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - `2026-11-30T02:31:12Z WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - `2026-11-30T02:37:45Z WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - `2026-11-30T02:41:30Z WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - `2026-11-30T02:46:45Z WARN  parse   row=78 dropped: amount "2,017.48" is not a number`

   I stripped the commas and summed them with awk: **19522.25**. That equals 1482913.27 − 1463391.02 to the cent.
3. The row counts reconcile. The last log line is `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`, and the sum line is `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`.
   - 48266 summed + 374 duplicate-id drops + 36 bad-date or empty-id drops + 9 comma-amount drops = 48685.
4. `exit=0` was reported even though rows were dropped. `bin/ingest.sh:4` is `set -eu`, and the parse WARNs go only to the log (`bin/ingest.sh:13`: `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`). Nothing fails or alerts on drops, so the loss was silent.
5. Duplicate drops look legitimate. `lib/dedupe.awk:5` is `  if (seen[id]++) {`, and the README says ids are unique across all batches, so duplicates are mirror re-sends. I did not check that the dropped duplicates carried the same amount as the kept rows. The log has no amounts for them, and the gap is already fully explained.

## Hypotheses
- The cause is observation 1, and the fix belongs in `lib/parse.awk`. Accept comma-grouped amounts, then strip the commas before printing. For example, widen the regex to also allow `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`, then run `gsub(/,/, "", amount)` before `print id, date, amount` at line 18. `sum.awk` does `total += $3`, so it needs a plain number.
- A comma-grouped amount must not be allowed to shift columns downstream. The field separator is `;`, so the comma is not a field problem.
- How to test: build a small batch dir with a header, one row `TX-1;2026-11-30;Acme;1,204.50` and one row `TX-2;2026-11-30;Acme;10.00`. Run `sh bin/ingest.sh <dir> <outdir>` and expect `total 1214.50` and `records 2`. Before the fix it gives `total 10.00` and `records 1`.

## Open questions
- The 36 bad-date and empty-id drops have no amounts in the log, so I can't tell whether they should count. The 9 comma rows already explain the whole gap, so these 36 are probably correct drops. Whether the bank counts them can't be checked, because the batch files are gone.
- Other formats might appear in future data, such as a European `1.204,50`, a currency symbol, or parentheses for negatives. I saw none in the log. Decide whether to handle them or only the comma-grouped `1,204.50` form.
- The log's `row=N` values are small (per batch). In the code, `NR` in `parse.awk` is global across the concatenated stream. The log was apparently written by a different or older wrapper that counts rows per batch. This doesn't affect the cause, but don't rely on `row=` to locate rows.

## Where to look first
- `lib/parse.awk:14-18`: the amount validation and the output line. This is where the fix goes.
- `lib/sum.awk:4`: confirm it only receives plain numbers.
- `bin/ingest.sh:11-15`: the pipeline, if you also want to surface drop counts. That is optional.

## Not examined
- `.git` history: there is only one commit, `e7845b9 task t1_needle`.
- The rest of the log (mirror timeouts, upload 503s, cache and gc noise). It has no bearing on totals, and `exit=0` and the row reconciliation show nothing else was lost.
- I did not run `bin/ingest.sh` or write a repro. The batch data is gone, and the task was to investigate only.
