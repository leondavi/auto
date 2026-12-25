# Findings

**Summary:** Proven. `lib/parse.awk` rejects amounts that have a thousands separator (e.g. `1,204.50`). On 2026-11-30 nine such rows were dropped. Their amounts add up to 19522.25, which is exactly the gap: 1482913.27 − 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk`: strip the `,` thousands separators from `amount` before the number check.

## Observations
1. `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. The regex has no room for commas, so these rows are dropped at `lib/parse.awk:15`: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
2. The log has exactly 9 "is not a number" drops, and every one is a comma-grouped amount:
   - `logs/ingest-2026-11-30.log:166` `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322` "2,310.00", `:611` "1,050.75", `:754` "3,999.99", `:1025` "1,120.00", `:1203` "1,486.20", `:1463` "5,000.00", `:1605` "1,333.33", `:1786` `2026-11-30T02:46:45Z WARN  parse   row=78 dropped: amount "2,017.48" is not a number`
   - Sum = 19522.25, which matches the discrepancy to the cent.
3. Other drops in the log: 374 `dropped: duplicate id` (dedupe), 29 `bad date ""`, 7 `empty id`. These rows have no amount in the log, and the comma rows alone explain the whole gap. So the dedupe, date and empty-id drops look correct and need no change.
4. Pipeline order is `bin/ingest.sh:11-15`: clean → parse → dedupe → sum. `lib/sum.awk:4` `  total += $3` would turn "1,204.50" into 1, so commas must be removed in parse, not left for sum.

## Hypotheses
None open. Suggested fix in `lib/parse.awk`, after line 5: `gsub(/,/, "", amount)`. A stricter version only strips commas when the amount matches `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`. Test it with a temp batch dir holding a CSV with a header and rows such as `TX-1;2026-11-30;x;1,204.50` and `TX-2;2026-11-30;y;10.00`. Run `sh bin/ingest.sh <dir> <outdir>` and expect `total 1214.50` and `records 2`.

## Open questions
- Do any batches use other formats (European `1.204,50`, or a quoted amount containing `;`)? This log shows none.

## Where to look first
- `lib/parse.awk` lines 5 and 14: the only place the fix is needed.

## Not examined
- I did not check the log's DEBUG/ERROR noise (cache, mirror, upload) in detail. It does not touch the totals.
