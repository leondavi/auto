# Findings

- **Summary:** Cause found. `lib/parse.awk` drops any row whose amount has a thousands separator (e.g. `1,204.50`). That night 9 rows were dropped this way. Together they add up to 19522.25, which is exactly the gap (1482913.27 − 1463391.02). The fix belongs in `lib/parse.awk`.

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. The regex does not allow commas, so the row is dropped with `lib/parse.awk:15` (`... dropped: amount \"" amount "\" is not a number"`) and `next`.
2. The log has exactly 9 "not a number" drops. All of them are comma-formatted amounts:
   - `logs/ingest-2026-11-30.log:166` `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - :322 "2,310.00", :611 "1,050.75", :754 "3,999.99", :1025 "1,120.00", :1203 "1,486.20", :1463 "5,000.00", :1605 "1,333.33", :1786 "2,017.48"
   - Their sum (commas removed) = **19522.25**. This equals the gap to the cent. I computed it with awk over the log.
3. Other drops in the log (`bad date ""` and `dedupe ... duplicate id`), plus cache, mirror and upload errors, are not needed to explain the gap. The amount drops account for all of it.
4. Pipeline: `bin/ingest.sh:11-15` runs cat → clean.awk → parse.awk → dedupe.awk → sum.awk.

## Fix
In `lib/parse.awk`, strip the thousands commas before validating. For example, after line 5 add `gsub(/,/, "", amount)`. A stricter version would only accept `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$` and then strip the commas. Note: FS is `;`, so commas in amounts are safe to strip.

## Open questions
- I did not check whether `lib/clean.awk` or `lib/sum.awk` would also mishandle commas. awk's numeric conversion of "1,204.50" gives 1, so make sure the commas are stripped before sum.awk.
- I could not replay the batches, because the batch files are gone.

## Where to look first
- `lib/parse.awk` (the fix), then `lib/clean.awk` (for any existing normalisation).

## Not examined
- clean.awk, dedupe.awk and sum.awk: I did not read them closely, because the gap was already fully explained.
