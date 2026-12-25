# Findings

**Summary:** Cause proven. `lib/parse.awk` rejects amounts that have thousands separators (e.g. `1,204.50`), so it drops those rows. On 2026-11-30, 9 rows were dropped this way. Their amounts add up to 19522.25, which is exactly the shortfall (1482913.27 − 1463391.02).

## Observations
- `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. Commas are not allowed, so the row is dropped at line 15/16 (`next`).
- The log has 9 lines like `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`. The amounts are 1,204.50, 2,310.00, 1,050.75, 3,999.99, 1,120.00, 1,486.20, 5,000.00, 1,333.33 and 2,017.48. I summed them with commas removed: **19522.25**, an exact match for the gap.
- Other drops are probably legitimate: 29 `bad date ""` (e.g. log:15) and 374 `duplicate id` (dedupe). They are not needed to explain the gap.
- Cache, mirror and upload ERROR/WARN lines (e.g. log:19, 36, 70) are noise.

## Fix location
In `lib/parse.awk`, before the check on line 14, remove the thousands separators: `gsub(/,/, "", amount)`. Optionally, accept only the `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` form before stripping. Make sure the cleaned amount is what gets printed on line 18.

## Open questions
- Whether `lib/clean.awk` should normalise amounts instead (I did not read it). Also how `lib/sum.awk` formats the total.

## Not examined
`bin/ingest.sh`, `lib/clean.awk`, `lib/dedupe.awk`, `lib/sum.awk`. The arithmetic already fully explains the gap.
