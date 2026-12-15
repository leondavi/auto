# Findings

**Summary:** Proven cause: `lib/parse.awk` throws away rows whose amount has a thousands separator (e.g. `1,204.50`). The 9 such rows in the log add up to exactly 19522.25, which is the whole gap (1482913.27 − 1463391.02 = 19522.25). The fix belongs in `lib/parse.awk`: strip the commas from the amount before checking it.

## Observations
1. `lib/parse.awk:14` `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` and `lib/parse.awk:15` print the warning and `next`. A comma-grouped amount fails this check and the row is dropped.
2. The log has 9 such drops:
   - `logs/ingest-2026-11-30.log:166` `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322` `... row=40 dropped: amount "2,310.00" is not a number`
   - `:611` `... row=64 dropped: amount "1,050.75" is not a number`
   - `:754` `... row=80 dropped: amount "3,999.99" is not a number`
   - `:1025` `... row=92 dropped: amount "1,120.00" is not a number`
   - `:1203` `... row=101 dropped: amount "1,486.20" is not a number`
   - `:1463` `... row=104 dropped: amount "5,000.00" is not a number`
   - `:1605` `... row=55 dropped: amount "1,333.33" is not a number`
   - `:1786` `... row=78 dropped: amount "2,017.48" is not a number`

   Their sum, checked with awk, is 19522.25. That equals the gap exactly.
3. Fields are split on `;` (`lib/parse.awk:2` `BEGIN { FS = ";"; OFS = ";" }`), so the comma stays inside field 4. Only the number check fails, not the field split.
4. The other drops look correct and are not part of the gap. These are `dropped: bad date ""` and `dropped: empty id` from the same parse step, and many `dedupe ... dropped: duplicate id` lines from `lib/dedupe.awk:5-6`. The amount drops account for the whole difference, so these others must be legitimate.

## Fix (for the next agent)
In `lib/parse.awk`, after the trim on line 5 (`  gsub(/^[ \t]+|[ \t]+$/, "", amount)`), add `gsub(/,/, "", amount)`. You could also tighten the check so it accepts only properly grouped thousands, e.g. `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`, before removing the commas. Keep the warning for amounts that really aren't numbers. `lib/sum.awk:4` (`total += $3`) would read `1,204.50` as 1, so the commas must be removed before the value is printed on line 18.

To test: make a temporary directory of CSVs (header `id;date;payee;amount`) with a row like `TX-1;2026-11-30;X;1,204.50`, then run `sh bin/ingest.sh <dir> <outdir>`. The total should include 1204.50.

## Open questions
- Can amounts arrive in other formats, such as quoted values, a currency sign, or a European `1.204,50`? Nothing in the log shows any.

## Where to look first
- `lib/parse.awk`: the only place that needs to change.

## Not examined
- Whether the "bad date" and "empty id" drops are correct. They are outside the gap, since the numbers reconcile exactly.
- The log's fetch, gc, cache and upload lines. They are just noise.
