# Findings: 2026-11-30 ingest shortfall

**Summary:** The shortfall (1482913.27 − 1463391.02 = 19522.25) is fully explained by 9 rows whose amounts had thousands separators (e.g. `1,204.50`). `lib/parse.awk` rejects them as "not a number". Fix in `lib/parse.awk`: strip `,` from amount before validation.

## Observations
- `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` rejects amounts containing commas.
- Log has exactly 9 such drops (logs/ingest-2026-11-30.log lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786), e.g. line 166:
  `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
  Amounts: 1,204.50 + 2,310.00 + 1,050.75 + 3,999.99 + 1,120.00 + 1,486.20 + 5,000.00 + 1,333.33 + 2,017.48 = **19522.25**, which is exactly the gap.
- Other drops are probably correct and don't affect the gap: 374 `dedupe ... duplicate id`, 29 `bad date ""`, 7 `empty id`. Mirror timeouts, upload 503s and cache evictions are unrelated noise.

## Fix suggestion
In `lib/parse.awk`, after line 5 (`gsub(/^[ \t]+|[ \t]+$/, "", amount)`), add `gsub(/,/, "", amount)`. Fields are split on `;`, so commas inside the amount are safe to strip. Keep the regex check on line 14.
Note: `sum.awk` adds `$3` as a number. In awk, `"1,204.50"+0` = 1, so stripping must happen before the sum (parse.awk is the right place).

## Hypotheses
None open; the arithmetic match is exact.

## Open questions
- Could amounts ever use a comma as the decimal separator (e.g. `1204,50`)? The log only shows the thousands-separator form.
- The row numbers in the log are global NR across the concatenated stream, not per batch.

## Where to look first
- `lib/parse.awk` (cause and fix site).
- `bin/ingest.sh:11-15` (the pipeline: clean → parse → dedupe → sum).

## Not examined
- The batch CSVs no longer exist, so the fix can't be tested on real data. Test it with a small synthetic CSV via `sh bin/ingest.sh <dir> <out>`.
- The 374 duplicate-id drops weren't checked one by one. Since the 9 comma amounts already account for the whole gap, they look legitimate.
