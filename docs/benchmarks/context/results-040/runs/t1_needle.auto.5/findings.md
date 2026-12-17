# Findings: 2026-11-30 ingest shortfall

**Summary:** Proven cause: `lib/parse.awk` rejects amounts that use a thousands separator (e.g. `1,204.50`). Nine rows were dropped that way. Their amounts add up to exactly 19522.25, which is the gap (1482913.27 − 1463391.02). The fix belongs in `lib/parse.awk`: remove the commas from the amount before the numeric check.

## Observations
- `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. This regex does not allow commas, so these rows are dropped at `lib/parse.awk:15`.
- These lines in `logs/ingest-2026-11-30.log` show the dropped amounts:
  - :166 `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
  - :322 `"2,310.00"`, :611 `"1,050.75"`, :754 `"3,999.99"`, :1025 `"1,120.00"`, :1203 `"1,486.20"`, :1463 `"5,000.00"`, :1605 `"1,333.33"`, :1786 `"2,017.48"`
  - Their sum is 19522.25, which matches the shortfall to the cent.
- The other drops in the log look like legitimate rejections and are not needed to explain the gap: 374 duplicate ids (`lib/dedupe.awk:6`), 29 bad dates and 7 empty ids.
- Amounts are not quoted, so the commas do not break the `;` field split. The whole field `1,204.50` arrives as `$4`.

## Hypotheses
- Fix: in `lib/parse.awk`, after line 5, add `gsub(/,/, "", amount)`. A stricter option is to accept only `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$` and then remove the commas. To test, feed a row such as `x1;2026-11-30;p;1,204.50` through `sh bin/ingest.sh <dir>` and check that the total includes it.

## Open questions
- Whether any source could send a comma as the *decimal* separator (e.g. `1204,50`). If so, a blind comma strip would be wrong. The log shows only the `n,nnn.nn` form.

## Where to look first
- `lib/parse.awk`: the only place that needs to change.

## Not examined
- The 49 WARN lines from other components, which do not match the parse/dedupe pattern. I did not read them because the 9 parse drops already explain the whole gap.
- Batch files are gone, so I did not reproduce the run.
