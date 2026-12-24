# Findings

- **Summary:** Proven cause: `lib/parse.awk` throws away rows whose amount has a thousands separator (e.g. `"1,204.50"`). Those dropped amounts add up to exactly the shortfall: 1482913.27 − 1463391.02 = 19522.25. The fix goes in `lib/parse.awk`.

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` rejects any amount that contains a comma. Then `lib/parse.awk:15` logs `dropped: amount "..." is not a number` and the row is skipped.
2. `logs/ingest-2026-11-30.log:166` — `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number` (one example).
3. The log has 9 "not a number" lines. I removed the commas and summed their amounts with awk: the total is **19522.25**, exactly the gap.
4. Other warnings are not the cause. "bad date" drops (e.g. log:15 `row=107 dropped: bad date ""`) have empty dates, and the "duplicate id" drops come from dedupe. The cache, mirror and upload ERROR/WARN lines are noise.

## Fix
In `lib/parse.awk`, remove thousands-separator commas from `amount` before the check on line 14, for example `gsub(/,/, "", amount)` after line 5. Keep the regex so real garbage is still rejected. A stricter version would accept only the pattern `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$` before removing the commas. `sum.awk` and `dedupe.awk` need no changes if the commas are removed in parse.

## Open questions
- Can amounts use other formats, such as quotes or currency symbols? The log shows only comma separators.

## Not examined
- `lib/dedupe.awk` and `lib/sum.awk` in detail. The gap is fully explained without them.
