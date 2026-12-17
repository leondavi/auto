# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary
The cause is proven. `lib/parse.awk` rejects amounts written with thousands separators (for example `"1,204.50"`) and drops those rows. The nine rows dropped this way in the 2026-11-30 log sum to exactly 19522.25, which equals the bank total minus our total (1482913.27 - 1463391.02). The fix belongs in `lib/parse.awk`, and no change is needed to the other stages to fix this gap.

## Observations

1. **The validation regex rejects commas.** `lib/parse.awk:14`:
   `if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   Only plain digits with an optional decimal part pass. Amounts such as `1,204.50` fail and the row is dropped.

2. **The amount is only trimmed, never normalised.** `lib/parse.awk:4-5`:
   `id = $1; date = $2; amount = $4`
   `gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   Only leading and trailing whitespace is removed. Thousands separators are left in place, so the regex at line 14 sees them.

3. **The drop is logged, and the log shows exactly this reason.** `lib/parse.awk:15` writes `WARN  parse   row=NR dropped: amount "..." is not a number` to stderr. The log has 9 such lines, for example:
   `logs/ingest-2026-11-30.log:166: 2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   `logs/ingest-2026-11-30.log:322: 2026-11-30T02:08:42Z WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   `logs/ingest-2026-11-30.log:611: 2026-11-30T02:15:51Z WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   The other 'not a number' lines are at 1025, 1203, 1463, 1605, 1786 and 754 (3,999.99).

4. **Sum check (run by me, read-only).** An awk one-liner over the log summed the amounts in the 'is not a number' lines. The result was 9 rows totalling 19522.25, matching the discrepancy to the cent.

5. **Pipeline wiring.** `bin/ingest.sh:11-15`:
   `cat "$src"/*.csv | awk -f clean.awk | awk -f parse.awk 2>>"$log" | awk -f dedupe.awk 2>>"$log" | awk -f sum.awk > "$out/totals.txt"`
   Parse output is `id;date;amount` (`lib/parse.awk:18`), and `lib/sum.awk:4` reads `$3` as the amount, so the column layout is consistent. `sum.awk` itself is correct as written. It has no validation and adds whatever it receives.

6. **Other drops, not part of the gap.** The log also has 36 rows dropped for `bad date ""` or `empty id`, and 374 `WARN  dedupe ... dropped: duplicate id` lines. The exact match with the 9 comma rows suggests these 36 and the dedupe drops are not part of the 19522.25 gap. I did not verify this for the dedupe drops, because the log does not record their amounts.

7. **Documentation.** `README.md:7-10` says "Rows are cleaned, parsed and validated", and "Transaction ids are unique across all batches". The second claim is relevant to the dedupe stage (see Hypotheses).

## Hypotheses

- **H1 (most likely, supported by the sum check):** Fix `lib/parse.awk` to strip thousands separators from the amount before validation. For example, add `gsub(/,/, "", amount)` after line 5, so that `1,204.50` becomes `1204.50` and passes line 14. Test: re-run `sh bin/ingest.sh <batch-dir> <tmp-out>` on the same batches, and expect `total` to rise by 19522.25 relative to the old run. The batch files are gone, so this test needs a reconstructed batch or a new night's batch.
- **H2 (lower confidence):** Dedupe may be dropping genuine rows, since `lib/dedupe.awk:4-5` drops any repeated `$1`. The README says ids are unique across batches, so this is probably fine. The bank total matching exactly after the H1 sum suggests the dedupe drops are correct, but this is not proven.

## Open questions

- Whether the bank's 1482913.27 also includes the 36 'bad date' / 'empty id' rows. The exact match with the 9 comma rows suggests it does not, but I could not confirm this.
- Whether any other amount formats exist, such as a currency symbol, a leading `+`, or a trailing minus. The log only shows the comma case.
- Whether the 374 dedupe drops are all true mirror re-sends. The log does not record the amounts of dropped rows, so it cannot be checked from the log alone.
- Whether `out/totals.txt` currently exists in this repository, and whether it still holds the 1463391.02 figure. Nothing in `out/` appeared in the file listing.

## Where to look first

1. `lib/parse.awk` lines 4-5 and 14. This is where the comma handling belongs. Strip `,` from `amount` before the regex test at line 14.
2. `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786. These are the 9 dropped rows that explain the gap.
3. `bin/ingest.sh:11-15` for the pipeline order, to confirm that parse runs before dedupe and sum.
4. `lib/dedupe.awk:4-5` only if you want to re-check H2.

## Not examined

- `.git` history. I looked at the object list but did not run `git log` or `git diff`, since the history did not bear on the cause and the working tree is clean.
- The batch files. They were deleted after the run, as the README notes, so they are not available to test against.
- The remaining 374 dedupe log lines and the 36 bad-date/empty-id lines, beyond sampling the first few. These were counted but not checked row by row.
- Whether a git commit changed `parse.awk` recently. I did not check this, since it does not change the cause.
