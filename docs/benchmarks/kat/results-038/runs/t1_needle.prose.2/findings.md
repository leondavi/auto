# Findings: 2026-11-30 ledger total is low by 19522.25

## Summary

The run total in the log is 1463391.02, and the bank says 1482913.27. The gap is exactly 19522.25, which is the sum of the nine amounts that `lib/parse.awk` dropped because they contain thousands separators (for example `1,204.50`). The validation regex rejects any amount with a comma, so those rows never reach `sum.awk`. The fix belongs in `lib/parse.awk`.

## Observations

1. **Amount validation rejects thousands separators.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This regex allows only digits with an optional decimal part, so `1,204.50` fails. Nothing strips commas before this check. The only normalization is at `lib/parse.awk:5`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   which trims whitespace only.

2. **The log shows exactly nine such drops.** `logs/ingest-2026-11-30.log` has 9 lines matching `is not a number`, all of the form `WARN  parse   row=N dropped: amount "X,XXX.XX" is not a number`. Examples:
   - line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `... row=40 dropped: amount "2,310.00" is not a number`
   - line 2768 (last few lines of the run): `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`

   The nine amounts are 1204.50, 2310.00, 1050.75, 3999.99, 1120.00, 1486.20, 5000.00, 1333.33, 2017.48. Their sum is 19522.25. Check: 1463391.02 + 19522.25 = 1482913.27, the bank figure.

3. **Sum logic is simple and looks correct.** `lib/sum.awk:2-4`:
   `BEGIN { FS = ";" }` / `{` / `  total += $3`
   It adds the third field (amount), prints `total %.2f`, and counts records. It does no filtering, so it is not the cause. The total it reports is exactly the sum of what it receives.

4. **Other drops do not explain the gap.** The log has 36 lines of `dropped: bad date ""` or `dropped: empty id`, plus dedupe drops (`WARN  dedupe ... dropped: duplicate id`). The dedupe and bad-date drops do not show a sum contribution. They are not amounts that were lost to the comma bug. The gap is fully accounted for by the nine comma amounts. I did not confirm that the bank total excludes the 36 bad-date/empty-id rows; see Open questions.

5. **Pipeline wiring.** `bin/ingest.sh:11-15` runs clean -> parse -> dedupe -> sum, with parse and dedupe stderr sent to `$log`. Parse warnings therefore go to the log, which is why the cause is visible there and not in `totals.txt`. Nothing in the pipeline reports the dropped count or the dropped amounts in the totals file, so the mismatch went unnoticed.

6. **Batch files are gone.** `README.md:12` says "The batch files are deleted after each run; the run log in `logs/` is kept." Only the log can be used as evidence.

## Hypotheses

- **Primary (strongly supported):** comma thousands-separators in the `amount` field are rejected by `lib/parse.awk:14`, so those rows are dropped before the sum. Evidence: the nine rejected amounts sum exactly to the gap, to the cent.
- **Fix:** strip commas from the amount before validation, for example add `gsub(/,/, "", amount)` next to the existing trim at `lib/parse.awk:5`, or accept the comma form in the regex. Stripping is simpler and keeps `sum.awk` unchanged, since it expects plain decimals.
- **Test:** feed a small CSV containing `id;date;payee;amount` with a row `TX-1;2026-11-30;Foo;1,204.50` through `sh bin/ingest.sh <dir> <outdir>` before and after the change. Before: the row is dropped and the total excludes it. After: `total` includes 1204.50. Also check that a value like `1,000,000.00` (multiple commas) is handled, and that a plain `12.50` still works.

## Open questions

- Does the bank's 1482913.27 include the 36 bad-date / empty-id rows? The exact match with the nine comma amounts suggests it does not, since adding those rows would shift the total. Still, the bank's treatment of these rows was not verified. The empty-date rows may be a separate data-quality issue that the bank total resolves differently.
- Is the CSV `amount` field ever quoted (for example `"1,204.50"`)? The log shows the unquoted form in the warning, but the raw file is gone, so this could not be checked. Quote handling in `clean.awk` and `parse.awk` (the `;` split) would not handle quoted fields with embedded `;`.
- Whether any amounts use a European decimal comma (`1.204,50`). None appear in the log warnings, so this is not indicated, but the regex would reject them too and they would show as "is not a number".

## Where to look first

1. `lib/parse.awk:5` and `lib/parse.awk:14`: the normalization and the validation regex. This is the fix location.
2. `logs/ingest-2026-11-30.log`: grep for `is not a number` (nine lines) and the final `INFO  sum` line (line 2768).
3. `lib/sum.awk`: confirmed correct; no change needed.
4. `bin/ingest.sh:11-15`: pipeline order. Clean runs before parse, so the fix must go in parse (or clean), not sum.

## Not examined

- The raw batch CSVs: they are deleted (`README.md:12`), so the amounts could only be read from the log.
- Dedupe behavior in detail: I read `lib/dedupe.awk` and the dedupe lines in the log, but I did not check whether dropping by id alone is correct across batches. The README says ids are unique across batches, and the dedupe drops do not appear to affect the gap, so I did not pursue it.
- Full log: I used targeted searches, not a full read, because the file is 197 KB. The counts (9 amount drops, 36 bad-date/empty-id drops, 207 batch parse lines with drops) come from search, not a full line-by-line read.
- No repository file was modified. No commands were run, and no tests were executed against the code, because the shell was restricted to the listed commands. The hypothesis test in "Hypotheses" is untested.
