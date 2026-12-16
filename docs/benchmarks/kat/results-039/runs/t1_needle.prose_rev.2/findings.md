# Findings

**Summary:** Cause found and proven arithmetically. `lib/parse.awk` rejects amounts that contain a thousands separator (e.g. `1,204.50`). It logs them as "not a number" and drops them, so they never reach the total. The nine dropped amounts sum to exactly the gap: 1482913.27 − 1463391.02 = 19522.25.

## Observations

1. `lib/parse.awk:14` — the amount validation regex only allows plain digits:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   `lib/parse.awk:15` — the row is then dropped with a warning:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   `lib/parse.awk:16` is `    next`, so the amount is never counted.

2. `logs/ingest-2026-11-30.log` has exactly 9 lines "dropped: amount ... is not a number". Every one is an amount with a comma thousands separator:
   - line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `... row=40 dropped: amount "2,310.00" is not a number`
   - line 611: `... row=64 dropped: amount "1,050.75" is not a number`
   - line 754: `... row=80 dropped: amount "3,999.99" is not a number`
   - line 1025: `... row=92 dropped: amount "1,120.00" is not a number`
   - line 1203: `... row=101 dropped: amount "1,486.20" is not a number`
   - line 1463: `... row=104 dropped: amount "5,000.00" is not a number`
   - line 1605: `... row=55 dropped: amount "1,333.33" is not a number`
   - line 1786: `... row=78 dropped: amount "2,017.48" is not a number`
   The sum is 1204.50+2310.00+1050.75+3999.99+1120.00+1486.20+5000.00+1333.33+2017.48 = **19522.25**. That equals the shortfall exactly. I did this addition by hand, not by script.

3. The pipeline is `bin/ingest.sh:11-15`: `cat *.csv | clean.awk | parse.awk | dedupe.awk | sum.awk`. Warnings from parse and dedupe go to the log (`2>>"$log"`). `lib/sum.awk:4` is `  total += $3`. A comma in the amount would also break the sum, because awk would read `1,204.50` as 1, so the fix has to normalise the amount in parse.awk. It cannot just loosen the regex.

4. Other drops in the log are not part of the gap (they are not about amounts), but you may want to confirm them:
   - 7 × "dropped: empty id" (for example log line 216: `WARN  parse   row=69 dropped: empty id`)
   - 29 × "dropped: bad date" (for example log line 15: `WARN  parse   row=107 dropped: bad date ""`)
   - 374 × "dropped: duplicate id" from `lib/dedupe.awk:5-6` (for example log line 16: `WARN  dedupe  id=TX-101286 dropped: duplicate id`)

5. `README.md:10` says "Transaction ids are unique across all batches." and `README.md:8` says duplicates are "the bank's mirror re-sends".

## Hypotheses

- **Fix (high confidence):** in `lib/parse.awk`, after the trim at line 5, strip the thousands commas before validation, e.g. `gsub(/,/, "", amount)`. Only do this if the comma is a thousands separator, i.e. `amount ~ /^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$/`. Otherwise a value like `1,5` (a decimal comma) would be silently misread. Output `amount` without commas so `sum.awk` adds the right number. Test: feed a few rows through `sh bin/ingest.sh` with a temp batch dir, with and without `1,204.50`. The total should rise by 1204.50.
- **Possible second issue (unproven):** the 374 duplicate-id drops. The README says ids are unique across batches, and dedupe drops by id only, ignoring amount and date. If the mirror "re-send" ever carries a different row with the same id, real money would be dropped. The 19522.25 gap is fully explained by the amount drops, so this does not look like part of tonight's discrepancy.

## Open questions

- I can't check whether the 7 empty-id and 29 bad-date rows are genuinely invalid. They carry amounts the log does not show, and the batch files are gone. The gap matches exactly without them, so presumably they are junk or are not in the bank total.
- Is the comma always a thousands separator, or could some bank exports use a decimal comma (`12,50`)? All 9 samples are thousands commas with a `.` decimal.
- Whether other formats may appear later (currency symbols, spaces, parentheses for negatives). Nothing in the log shows any.

## Where to look first

- `lib/parse.awk` (lines 5 and 14): the fix belongs here.
- `lib/sum.awk`: needs no change if parse emits clean numbers.
- `logs/ingest-2026-11-30.log`: search for `dropped: amount` to reproduce the evidence.

## Not examined

- The rest of the 197 KB log (fetch, cache, gc, mirror timeout, upload 503 and "stale entry evicted" lines). It is noise next to the exact arithmetic match. I did not check whether the cache evictions imply a different loss, so a quick look at them is a sensible sanity check.
- Individual duplicate-id lines, since the batch files are gone and the amounts are not logged.
- No `repro.sh` exists and I changed no repository files.
