# Findings: 2026-11-30 ingest shortfall

**Summary:** Cause found. The shortfall (1482913.27 - 1463391.02 = 19522.25) is exactly the sum of 9 rows that `lib/parse.awk` dropped because their amounts have thousands separators (e.g. `1,204.50`). The fix goes in `lib/parse.awk`: strip the commas before the numeric check.

## Observations
1. `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` rejects any amount with a comma, and line 15 then drops the row with `next`.
2. The log has exactly 9 "is not a number" drops, and all of them have comma separators:
   - `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322` `"2,310.00"`, `:611` `"1,050.75"`, `:754` `"3,999.99"`, `:1025` `"1,120.00"`, `:1203` `"1,486.20"`, `:1463` `"5,000.00"`, `:1605` `"1,333.33"`, `:1786` `"2,017.48"`
   - Added up by hand, these come to exactly **19522.25**, which is the whole gap.
3. Other WARN drops in the log: 374 dedupe "duplicate id", 29 parse "bad date", and 7 parse "empty id". Since the comma rows alone explain the gap to the cent, these other drops look correct as they are.
4. `lib/sum.awk:4`: `  total += $3`. If commas ever got through to this point, awk would read `1,204.50` as 1, so the commas must be removed in parse and not left for sum to handle.

## Fix (for next agent)
In `lib/parse.awk`, after line 5 (`gsub(/^[ \t]+|[ \t]+$/, "", amount)`), add `gsub(/,/, "", amount)`. A stricter option: strip commas only when the amount matches `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`, so badly formed values are still rejected. Line 18 already prints the cleaned `amount`, so nothing else needs changing.

## Hypotheses
None open. The match to the cent confirms the cause.

## Open questions
- The batch CSVs are gone, so this can't be re-run on the real data. Test it with a synthetic batch dir instead (`sh bin/ingest.sh <dir> <outdir>`), including a row like `x1;2026-11-30;p;"1,204.50"`. Note that the amounts in the log show no quotes.
- `row=NR` in the parse warnings counts rows after `clean.awk` across all files combined, not the row number in the original file. This is cosmetic only.

## Where to look first
`lib/parse.awk` lines 4–17. `bin/ingest.sh:11-15` shows the order of the pipeline: clean → parse → dedupe → sum.

## Not examined
I did not read the INFO/DEBUG/ERROR lines in the log (cache, HTTP archive errors, mirror messages) closely, because the 9 dropped amounts already account for the full gap.
