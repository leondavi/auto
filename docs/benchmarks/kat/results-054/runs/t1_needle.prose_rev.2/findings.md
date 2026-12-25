# Findings

**Summary:** Cause found and proven arithmetically. `lib/parse.awk` rejects amounts with a thousands separator (e.g. `1,204.50`) as "not a number", so those rows are dropped from the total. The 9 such rows in the log sum to exactly the gap (19522.25).

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   Only plain digits with an optional `.dd` pass. `1,204.50` fails, and line 15 logs the drop and line 16 does `next`. The row never reaches the sum.
2. `lib/parse.awk:15` — `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   The log has 9 such lines (all in `logs/ingest-2026-11-30.log`), for example:
   `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   The nine amounts are 1,204.50; 2,310.00; 1,050.75; 3,999.99; 1,120.00; 1,486.20; 5,000.00; 1,333.33; 2,017.48.
   I summed them with awk, commas removed: **19522.25**. The reported gap is 1482913.27 − 1463391.02 = **19522.25**. This is an exact match.
3. `lib/sum.awk:4` — `  total += $3` is fine. It takes whatever survives the earlier stages.
4. `bin/ingest.sh:11-15` — the pipeline is `cat *.csv | clean | parse | dedupe | sum`. Parse and dedupe warnings go to `$INGEST_LOG`. The totals file gets only the sum.
5. Other drops in the log, which do not explain the gap:
   - 7 × `parse ... dropped: empty id`
   - 29 × `parse ... dropped: bad date ""`
   - 374 × `dedupe ... dropped: duplicate id`
   - 49 mirror timeout warnings, which are noise.
   The README says the bank mirror re-sends rows and ids are unique across batches, so dedupe drops look legitimate. The first 3 `bad date ""` and 7 `empty id` drops are not proven harmless (see open questions).
6. `lib/dedupe.awk:5` — `  if (seen[id]++) {`. This keys on id only. It is correct per the README, but see the open questions.

## Hypotheses
Proven for the 19522.25 gap. To confirm the fix, build a CSV with a row like `TX-1;2026-11-30;Acme;1,204.50` and run `sh bin/ingest.sh <dir> <outdir>`. Before the fix, the row is dropped and a warning is logged. After the fix, the total should include 1204.50.

## Where the fix belongs
`lib/parse.awk`, around lines 4-5 and 14. Strip thousands commas from `amount` before validating, for example `gsub(/,/, "", amount)` next to the existing trim on line 5. Then print the normalised amount at line 18.
- Be careful that `;` is the field separator, so a comma in the amount is not a delimiter problem.
- Keep the validation regex strict after stripping.
- Consider failing loudly or reporting a dropped-row count and dropped-amount total in `out/totals.txt` or the log. Right now bad rows are silently excluded from the total.

## Open questions
- Why are the rows with an empty id (7) and an empty date (29) empty? They could be malformed rows, or they could be rows with a quoted payee that contains `;`, which would shift the columns. The log has no amounts for these, and the batch files are gone, so I couldn't check. They do not affect the proven gap, because the arithmetic already matches without them.
- Whether the amount formats include other variants, such as `1.204,50` or a currency symbol. None appear in the log.
- Whether any dedupe drop is a different transaction with a reused id. The README says this can't happen.

## Not examined
- Line-by-line reading of the log's INFO/DEBUG/ERROR lines (`accepted=`, `dropped=`, `rows=`, mirror/HTTP errors). They did not look relevant to the amount gap. I did not check whether they reconcile.
- `.git` history, since there is only one commit.
- I did not run `bin/ingest.sh`, because no batch data exists.
