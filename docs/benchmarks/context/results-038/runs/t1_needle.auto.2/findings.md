# Findings

**Summary:** Proven by arithmetic. `lib/parse.awk` drops amounts that use a thousands separator (e.g. `1,204.50`) because they fail its "is a number" check. The 9 dropped amounts add up to 19522.25, which is exactly the gap: 1482913.27 − 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk`: strip `,` from the amount before validating it.

## Observations
1. `lib/parse.awk:14` `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` rejects amounts that contain commas. `lib/parse.awk:15` logs the drop and `next` skips the row.
2. The log has 9 such drops, all with thousands separators:
   - `logs/ingest-2026-11-30.log:166` `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322` `"2,310.00"`, `:611` `"1,050.75"`, `:754` `"3,999.99"`, `:1025` `"1,120.00"`, `:1203` `"1,486.20"`, `:1463` `"5,000.00"`, `:1605` `"1,333.33"`, `:1786` `"2,017.48"`
   - Sum = 19522.25, which is the full discrepancy.
3. The logged run total matches the report: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`.
4. The other drops look legitimate and are not needed to explain the gap: 7 × `dropped: empty id`, 29 × `dropped: bad date ""`, and 374 dedupe drops (`lib/dedupe.awk:5` `  if (seen[id]++) {`).

## Hypotheses
- Fix: in `lib/parse.awk`, after the trim at line 5, add `gsub(/,/, "", amount)`. Keep the validation regex as it is, so real garbage is still rejected. If you prefer to be strict, only remove commas when the amount matches `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`.
- To test: make a temporary batch directory with a header plus rows such as `TX-1;2026-11-30;Foo;1,204.50` and `TX-2;2026-11-30;Bar;10.00`. Run `sh bin/ingest.sh <dir> <outdir>` and expect `total 1214.50` and `records 2`.

## Open questions
- Could amounts use other formats, such as a decimal comma (`1.204,50`) or a space as the thousands separator? None appear in this log.

## Where to look first
- `lib/parse.awk`: the only place that needs a change.

## Not examined
- The ERROR cache, upload and mirror lines in the log: they are infrastructure noise and don't affect the totals.
