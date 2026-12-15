# Findings: 2026-11-30 ingest total too low

**Summary:** Cause found. `lib/parse.awk` throws away any row whose amount has a thousands separator (for example `1,204.50`). That night it dropped 9 such rows, and their amounts add up to **19522.25**. That is exactly the gap: 1482913.27 − 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk`.

## Observations
1. `lib/parse.awk:14` `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` only accepts plain digits, so `1,204.50` fails and the row is dropped at `lib/parse.awk:15` (`dropped: amount "..." is not a number`).
2. The log has 9 of these drops. Their amounts with commas removed add up to 19522.25:
   - `logs/ingest-2026-11-30.log:166` `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322` `... row=40 dropped: amount "2,310.00" is not a number`
   - `:611` `... row=64 dropped: amount "1,050.75" is not a number`
   - `:754` `... row=80 dropped: amount "3,999.99" is not a number`
   - `:1025` `... row=92 dropped: amount "1,120.00" is not a number`
   - `:1203` `... row=101 dropped: amount "1,486.20" is not a number`
   - `:1463` `... row=104 dropped: amount "5,000.00" is not a number`
   - `:1605` `... row=55 dropped: amount "1,333.33" is not a number`
   - `:1786` `... row=78 dropped: amount "2,017.48" is not a number`
   (I checked the sum with awk: `sum 19522.25`.)
3. The pipeline drops rows for other reasons too. Counts from the log: 374 `duplicate id` (`lib/dedupe.awk:6`), 29 `bad date ""` and 7 `empty id` (`lib/parse.awk:11`, `:7`). The bank total is matched exactly without these rows, so they are dropped correctly and need no change. Example: `logs/ingest-2026-11-30.log:16` `2026-11-30T02:00:29Z WARN  dedupe  id=TX-101286 dropped: duplicate id`.
4. `lib/sum.awk:4` `  total += $3`: awk would read `1,204.50` as 1, so the fix has to remove the commas before the amount is passed on. Loosening the regex alone is not enough.

## Fix (where it belongs)
In `lib/parse.awk`, after the trim on line 5, accept amounts with thousands separators (for example `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$` or plain digits) and remove the commas (`gsub(/,/, "", amount)`) before the check on line 14 and the `print` on line 18. Keep rejecting values that really aren't numbers.

## Hypotheses
None open. The match to the cent is strong evidence. To test: feed a CSV with a `1,204.50` row through `sh bin/ingest.sh <dir> <out>` and check that the total includes 1204.50.

## Open questions
- Can the bank send other formats (for example `1.204,50`, spaces, currency symbols)? None appear in this log.

## Where to look first
- `lib/parse.awk`: the only file that needs to change.
- `lib/sum.awk`: it expects a clean numeric amount in field 3.

## Not examined
- Most of the INFO/DEBUG/ERROR log lines (cache, mirror, upload, gc). They don't bear on the total, since the dropped amounts already match the gap exactly.
