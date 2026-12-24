# Findings: 2026-11-30 ingest shortfall

**Summary:** Cause found. `lib/parse.awk` drops any amount that has a thousands separator (for example `1,204.50`). The 9 rows it dropped that night add up to exactly 19522.25, which is the whole gap (1482913.27 − 1463391.02). The fix goes in `lib/parse.awk`: strip the commas from the amount before the number check.

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` — this regex rejects commas, so the row is dropped at `lib/parse.awk:15–16`.
2. The log has exactly 9 "is not a number" drops. Every one has a comma-grouped amount:
   - `logs/ingest-2026-11-30.log:166` — `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322` — `... row=40 dropped: amount "2,310.00" is not a number`
   - `:611` — `... row=64 dropped: amount "1,050.75" is not a number`
   - `:754` — `... row=80 dropped: amount "3,999.99" is not a number`
   - `:1025` — `... row=92 dropped: amount "1,120.00" is not a number`
   - `:1203` — `... row=101 dropped: amount "1,486.20" is not a number`
   - `:1463` — `... row=104 dropped: amount "5,000.00" is not a number`
   - `:1605` — `... row=55 dropped: amount "1,333.33" is not a number`
   - `:1786` — `... row=78 dropped: amount "2,017.48" is not a number`
   Sum = 19522.25, which equals the gap exactly.
3. The log also has other drops: 29× `dropped: bad date ""`, 7× `dropped: empty id`, and many `dedupe ... duplicate id` lines. These do not explain the gap, because the comma amounts already account for all of it. They look like rows that really are invalid, or mirror re-sends, so leave that logic alone.
4. The fields are separated by `;` (`lib/parse.awk:2`), so a comma inside the amount does not break the field split.

## Fix (where it belongs)
In `lib/parse.awk`, after the trim at line 5, add `gsub(/,/, "", amount)`. Do this before the regex check on line 14. The cleaned value is printed on line 18, so `lib/sum.awk` will then add it correctly. (awk's `+=` would read `1,204.50` as 1, so the commas must be removed in parse.)

## Hypotheses
None open. The amounts match to the cent.

## Open questions
- Can amounts use other formats, such as a space or `.` as the thousands separator, or a decimal comma? Nothing like that appears in this log.

## Where to look first
- `lib/parse.awk` (the fix).
- `bin/ingest.sh` shows the pipeline order: clean → parse → dedupe → sum.

## Not examined
- I did not test with real batch files, because none exist. To test, build a small CSV dir with the header `id;date;payee;amount` and a row like `1;2026-11-30;x;1,204.50`, then run `sh bin/ingest.sh <dir> <outdir>`.
