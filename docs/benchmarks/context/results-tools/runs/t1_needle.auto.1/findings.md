# Findings: 2026-11-30 ingest shortfall

**Summary:** Cause found. `lib/parse.awk` dropped 9 rows because their amounts use a thousands separator (e.g. `1,204.50`). Those 9 amounts add up to **19522.25**, which is exactly the gap (1482913.27 − 1463391.02 = 19522.25). The fix belongs in `lib/parse.awk`: accept and normalise comma-grouped amounts.

## Observations
1. `lib/parse.awk:14` rejects any amount that contains a comma:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   `lib/parse.awk:15` logs the drop and skips the row:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
2. The log has 9 such drops, all valid money amounts with thousands separators:
   - `logs/ingest-2026-11-30.log:166` `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322` `"2,310.00"`, `:611` `"1,050.75"`, `:754` `"3,999.99"`, `:1025` `"1,120.00"`, `:1203` `"1,486.20"`, `:1463` `"5,000.00"`, `:1605` `"1,333.33"`, `:1786` `"2,017.48"` (each of these lines reads `... WARN  parse   row=N dropped: amount "<value>" is not a number`)
   - Sum: 1204.50+2310.00+1050.75+3999.99+1120.00+1486.20+5000.00+1333.33+2017.48 = 19522.25, which equals the gap to the cent.
3. The field separator is `;` (`lib/parse.awk:2` `BEGIN { FS = ";"; OFS = ";" }`), so a comma in the amount field does not split the record. Removing the commas is enough.
4. The other drops in the log look correct and do not affect the gap: 29 × `bad date ""`, 7 × `empty id`, 374 × `dropped: duplicate id` (from `lib/dedupe.awk:6`, mirror re-sends), plus `WARN  mirror  timeout ... retrying` noise.

## Hypotheses
- Proven by the arithmetic above. Suggested fix in `lib/parse.awk`: after the trim on line 5, run `gsub(/,/, "", amount)`, but only when the amount matches `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`, so that malformed values such as `1,2,3` are still rejected. The current validation then passes. Note that `{n}` intervals are not supported by some older awks (mawk before 1.3.4). The safer choice is to spell the pattern out, e.g. `^-?[0-9][0-9]?[0-9]?(,[0-9][0-9][0-9])+(\.[0-9]+)?$`.
- Test: create a temporary batch dir with a header plus rows like `t1;2026-11-30;X;1,204.50` and `t2;2026-11-30;Y;10.00`, run `sh bin/ingest.sh <dir> <outdir>`, and expect `total 1214.50` and `records 2`.

## Open questions
- Whether other locales could appear (e.g. `1.204,50`). None appear in this log.
- Whether the 374 duplicate-id drops are all true re-sends. The totals reconcile without them, so they appear correct.

## Where to look first
- `lib/parse.awk` lines 4–17: the only place the fix is needed.
- `bin/ingest.sh` shows the pipeline order: clean → parse → dedupe → sum.

## Not examined
- `README.md`: not read in detail. The batch CSVs no longer exist, so the fix could not be checked against the real data.
