# Findings: 2026-11-30 ingest total short by 19522.25

- **Summary:** Proven cause. `lib/parse.awk` rejects amounts that contain a thousands separator (e.g. `1,204.50`). Nine such rows were dropped on 2026-11-30, and their values add up to exactly 19522.25 = 1482913.27 − 1463391.02. The fix belongs in `lib/parse.awk`: strip the `,` separators before validating the amount.

## Observations
1. `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. The regex has no place for `,`, so values like `5,000.00` fail it and the row is dropped (line 15 prints the warning, then `next`).
2. The log has exactly 9 lines saying "is not a number", and every one has a comma-grouped amount:
   - `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322` "2,310.00", `:611` "1,050.75", `:754` "3,999.99", `:1025` "1,120.00", `:1203` "1,486.20", `:1463` "5,000.00", `:1605` "1,333.33", `:1786` "2,017.48" (all lines have the same format).
   - Sum with commas removed = **19522.25** (computed with awk). That is exactly bank 1482913.27 − ours 1463391.02.
3. `logs/ingest-2026-11-30.log:2768`: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`. This matches the reported wrong total.
4. Other rows dropped that night look legitimate and don't affect the gap: 374 `WARN dedupe ... duplicate id` (mirror re-sends, e.g. `:16`), 29 `bad date ""`, 7 `empty id`. Because the 9 comma rows alone explain the gap to the cent, these other drops are correct.
5. Pipeline in `bin/ingest.sh:11-15`: clean.awk → parse.awk → dedupe.awk → sum.awk. Fields are `;`-separated, so a `,` inside the amount does not break field splitting. Only the validation step fails.
6. `lib/sum.awk:4`: `  total += $3`. Even if validation let a value like `1,204.50` through, awk would read it as 1 (it stops at the comma). So the comma must be stripped and the value printed without it, not just allowed by the regex.

## Fix (where it belongs)
In `lib/parse.awk`, after the trim on line 5 (`gsub(/^[ \t]+|[ \t]+$/, "", amount)`), remove the grouping commas, e.g. `gsub(/,/, "", amount)`. Optionally make this stricter so only well-formed grouping is accepted: `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`. Then print the cleaned `amount` (line 18 already prints `amount`, so it will output the cleaned value). Keep rejecting values that really aren't numbers.

## Hypotheses
None open; the cause is proven by the exact match to the cent. To test: build a small batch dir with a header, one row with amount `1,204.50` and one with `10.00`, then run `sh bin/ingest.sh <dir> <out>`. Expected `total 1214.50 records 2`; the current code gives `total 10.00 records 1`.

## Open questions
- Could other formats show up, such as a space or `.` as the thousands separator, or a currency symbol? None appear in this log. Only comma grouping was seen.
- Could a whole batch have been lost without any WARN line (for example from the 46 `ERROR upload` / 43 `ERROR cache` lines)? Not needed to explain the gap, so not chased further.

## Where to look first
- `lib/parse.awk`: the amount validation (lines 5, 14-17). This is the only change needed.
- `lib/sum.awk`: confirms the amount must reach it with no commas.

## Not examined
- The meaning of the ERROR cache/upload and WARN mirror lines. The gap is fully explained without them.
- README.md was not read.
- The batch CSVs no longer exist, so nothing was rerun on real data.
