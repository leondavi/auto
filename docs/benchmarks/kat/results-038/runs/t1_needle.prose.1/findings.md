# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary

The cause is in `lib/parse.awk`. Its amount validation rejects amounts written with a thousands separator (for example `1,204.50`), so those rows are dropped before the sum. The nine rejected amounts in the 2026-11-30 log add up to exactly 19522.25, which is the gap between the bank total (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`. No repository file has been changed.

## Observations

1. **The validation regex rejects commas (most important).** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The pattern allows only an optional minus, digits, and an optional `.digits`. A comma fails the test, and the row is dropped with the warning on line 15 (`print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`).

2. **Nothing strips commas before validation.** `lib/parse.awk:4-5` sets `amount = $4` and then only trims spaces and tabs:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   `lib/clean.awk:2` only strips `\r`: `{ sub(/\r$/, "") }`. Neither file handles commas.

3. **The log shows exactly nine comma-amount drops, and they sum to the gap.** `logs/ingest-2026-11-30.log`:
   - line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `... row=40 dropped: amount "2,310.00" is not a number`
   - line 611: `... row=64 dropped: amount "1,050.75" is not a number`
   - line 754: `... row=80 dropped: amount "3,999.99" is not a number`
   - line 1025: `... row=92 dropped: amount "1,120.00" is not a number`
   - line 1203: `... row=101 dropped: amount "1,486.20" is not a number`
   - line 1463: `... row=104 dropped: amount "5,000.00" is not a number`
   - line 1605: `... row=55 dropped: amount "1,333.33" is not a number`
   - line 1786: `... row=78 dropped: amount "2,017.48" is not a number`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**.
   Bank minus ours: 1482913.27 − 1463391.02 = **19522.25**. The match is exact. A grep for `dropped: amount` returns only these nine lines.

4. **The reported total and record count.** `logs/ingest-2026-11-30.log:2768`:
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   `logs/ingest-2026-11-30.log:2770`: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   The difference, 419 rows, is the total of all parse and dedupe drops. The run exited 0, so the failure is silent.

5. **Pipeline order.** `bin/ingest.sh:11-15`:
   ```
   cat "$src"/*.csv \
     | awk -f "$here/lib/clean.awk" \
     | awk -f "$here/lib/parse.awk" 2>>"$log" \
     | awk -f "$here/lib/dedupe.awk" 2>>"$log" \
     | awk -f "$here/lib/sum.awk" > "$out/totals.txt"
   ```
   Parse runs before dedupe, and dedupe keys on the first field, which is the id. So fixing the amount regex in parse.awk will not change dedupe behaviour.

6. **Sum uses field 3 of the parse output.** `lib/sum.awk:4`: `  total += $3`. Parse prints `id, date, amount` with `OFS=";"`, so the amount is field 3. A stripped amount string such as `1204.50` converts cleanly in awk.

7. **README contract.** `README.md:7-10` says rows are "cleaned, parsed and validated, duplicates ... are dropped by transaction id", and that the total goes to `out/totals.txt`. It does not say how amounts are formatted.

## Hypotheses

- **H1 (strong, most likely the full cause):** thousands-separator amounts are dropped by the regex at `lib/parse.awk:14`. Evidence: the exact 19522.25 match in observation 3, and no other amount-related drops in the log. The fix is to remove commas from `amount` before the check, for example by adding `gsub(/,/, "", amount)` after the trim on line 5 of `lib/parse.awk`. A test: feed `id;date;payee;amount` rows containing `1,204.50` and `-2,000.00` through clean, parse and sum. The output should include both amounts, and parse should no longer warn about them. The batch files are gone, so this must use synthetic input.
- **H2 (not supported):** the dedupe drops (374 `WARN  dedupe` lines) account for part of the gap. The log does not record amounts for dropped duplicates, so this cannot be checked from the log. The exact match in H1 makes it unlikely, unless duplicate drops happen to cancel other errors.

## Open questions

- Are all comma amounts thousands separators, with `.` as the decimal point? Could any bank file use a comma as the decimal separator (`1204,50`)? If so, stripping every comma would turn `1204,50` into `120450`. The fix should handle the thousands-separator form only, or check for the decimal form explicitly.
- Are there negative amounts written with commas, such as `-1,000.00`? The log shows only positive ones. A fixed regex must handle a leading minus.
- Could the nine rows contain a duplicate id that dedupe would have dropped anyway? That would change the expected total after the fix. The fix should be checked against the bank's expected count, not only the amount.
- The earlier run on this batch set left no batch files, so the affected rows cannot be recovered from disk. Recovery would need the bank's originals.

## Where to look first

1. `lib/parse.awk`, lines 4-5 and 14. This is where amounts are read, trimmed, and validated. The fix goes here.
2. `logs/ingest-2026-11-30.log`, lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786. These are the nine rejected rows with the values to test against.
3. `logs/ingest-2026-11-30.log`, lines 2768-2770. Total, record count, and exit status.
4. `README.md`, lines 7-10. The documented contract. It should be updated to say that thousands separators are accepted, if the fix does that.

## Not examined

- **The `cache`, `mirror` and `upload` lines in the log** (stale cache evictions, mirror timeouts, HTTP 503 retries). Not examined in detail. The total matches the bank's gap exactly with the nine comma rows alone, so these do not appear to affect the sum. Their effect on what the bank received is unknown.
- **The `bad date ""` and `empty id` drops, and the 374 dedupe drops.** I checked their counts, not whether each one is correct. The log does not include the amounts for these rows.
- **Git history.** Only one commit exists (`767a0fa task t1_needle`), so there is no earlier version of `parse.awk` to compare.
- **Running the pipeline.** I did not run it. The batch files are gone, and piping commands were refused in this headless session, so the regex change is verified by reading only.
