# Findings

**Summary:** Proven cause: `lib/parse.awk` drops amounts written with a thousands separator (e.g. `1,204.50`) because they fail its "is a number" check. On 2026-11-30, 9 rows were dropped this way. Their amounts add up to 19522.25, which is exactly the shortfall (1482913.27 − 1463391.02). The fix belongs in `lib/parse.awk`: remove the commas before validating.

## Observations
- `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` rejects commas. Then `lib/parse.awk:15` logs the row and line 16 does `next`, so the row is dropped.
- The log has 9 drops of this kind, for example `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`. The others are at lines 322 (2,310.00), 611 (1,050.75), 754 (3,999.99), 1025 (1,120.00), 1203 (1,486.20), 1463 (5,000.00), 1605 (1,333.33) and 1786 (2,017.48). Together they add up to 19522.25, the exact gap.
- The other drops look legitimate and are not needed to explain the gap:
  - 29 × `bad date ""`
  - 7 × `empty id`
  - 374 × `dedupe ... duplicate id`, which are mirror re-sends (see `README.md`)
- `lib/parse.awk:5` trims only whitespace from the amount: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`.

## Suggested fix
In `lib/parse.awk`, after line 5, add `gsub(/,/, "", amount)`. The comma is not the field separator (FS is `;`), so this is safe. Optionally also allow a leading `+`. Test it with a small batch dir containing a row like `TX-1;2026-11-30;X;1,204.50` and run `sh bin/ingest.sh <dir> <out>`.

## Hypotheses
None open. The arithmetic match is exact.

## Open questions
- Can amounts ever use other formats, such as a decimal comma (`1.204,50`)? None appear in the log.

## Where to look first
- `lib/parse.awk`: the amount check.

## Not examined
- The DEBUG, cache and mirror lines in the log. They are unrelated to the totals.
