# Findings: 2026-11-30 ingest shortfall

**Summary:** Proven. `lib/parse.awk` drops rows whose amount has a thousands separator (e.g. `1,204.50`). The 9 rows it dropped add up to 19522.25, which is exactly the gap (1482913.27 − 1463391.02). Fix the amount handling in `lib/parse.awk`.

## Observations
1. `lib/parse.awk:14` `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`: this regex does not accept commas, so those rows are dropped with a warning.
2. The log has 9 such drops, for example `logs/ingest-2026-11-30.log:166` `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`. The others are at lines 322, 611, 754, 1025, 1203, 1463, 1605 and 1786, with amounts 2,310.00, 1,050.75, 3,999.99, 1,120.00, 1,486.20, 5,000.00, 1,333.33 and 2,017.48. With commas removed they sum to **19522.25**, which equals the shortfall exactly.
3. The other WARN/ERROR lines in the log are counted below. They do not explain the gap: the total already matches without them.
   - 374 `dedupe ... duplicate id`. This is expected: the bank mirror re-sends rows.
   - 29 `bad date ""`
   - 7 `empty id`
   - Noise from mirror, upload and cache.

## Where the fix belongs
- `lib/parse.awk` around lines 5 and 14. Strip thousands separators from `amount` before validating, for example `gsub(/,/, "", amount)` after line 5. Or accept `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` and then remove the commas. The amount must be printed without commas at line 18: `lib/sum.awk:4` `  total += $3` would read `1,204.50` as 1.
- Don't change dedupe, clean or sum.

## Open questions
- Can the bank send European formats (`1.204,50`)? The log only shows the comma-thousands form.
- Should the empty-date and empty-id drops be kept? The total doesn't need them.

## Not examined
- I couldn't test with the actual batch CSVs because they were deleted. The next agent can test with a small sample CSV containing a `1,204.50` amount, run through `sh bin/ingest.sh <dir> <out>`.
