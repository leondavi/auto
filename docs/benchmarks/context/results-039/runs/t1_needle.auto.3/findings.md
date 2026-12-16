# Findings: 2026-11-30 ingest shortfall

**Summary:** Found the cause. `lib/parse.awk` drops any amount that has a thousands separator (for example `1,204.50`). On 2026-11-30 it dropped 9 such rows, and they add up to 19522.25. That is exactly the gap: 1482913.27 − 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk`: remove the `,` thousands separators before checking the amount.

## Observations
1. `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` rejects commas. Line 15 logs the row and skips it with `next`:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
2. The log has exactly 9 "is not a number" drops, and every one uses a comma as the thousands separator:
   - `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322` "2,310.00", `:611` "1,050.75", `:754` "3,999.99", `:1025` "1,120.00", `:1203` "1,486.20", `:1463` "5,000.00", `:1605` "1,333.33", `:1786` "2,017.48"
   - With the commas removed they sum to **19522.25**, which equals the shortfall to the cent. I checked this with awk on the log.
3. The other drops in the log appear to be correct and should not be counted:
   - 7× `dropped: empty id`
   - 29× `dropped: bad date ""`
   - 374× `dedupe ... dropped: duplicate id` (the README says ids are unique across batches and the mirror re-sends rows)
   Since the comma rows alone account for the whole gap, these drops are not part of the shortfall.
4. `lib/sum.awk:4`: `  total += $3`. If the commas were passed through, awk would read `1,204.50` as 1. So you must strip the commas, not just loosen the regex.

## Hypotheses
- This is effectively proven by the exact match. Suggested fix in `lib/parse.awk`, after line 5: `gsub(/,/, "", amount)`. Better still, only strip commas that are in valid grouping positions, e.g. accept `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$` and then remove them. Keep the existing validation for everything else.
- Test it: create a temporary batch dir holding a CSV with a header and rows such as `TX-1;2026-11-30;A;1,204.50` and `TX-2;2026-11-30;B;10.00`. Run `sh bin/ingest.sh <dir> <outdir>` and expect `total 1214.50` and `records 2`.

## Open questions
- Could other formats show up, such as European `1.204,50` or a currency symbol? None appear in this log. The 9 dropped values all use the US style.

## Where to look first
- `lib/parse.awk` lines 4–17: amount normalisation and validation.
- `lib/sum.awk` only matters for confirming that amounts reach it with no commas.

## Not examined
- The log's INFO, DEBUG and ERROR lines (cache, upload, mirror timeouts). Those components are not in the code path, and the gap is fully explained without them.
