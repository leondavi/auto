# Findings: 2026-11-30 ledger undercount

## Summary

The run's total (1463391.02) is short of the bank's (1482913.27) by exactly 19522.25. The log shows that nine rows were dropped in `lib/parse.awk` because their amounts contained a thousands separator (for example `"1,204.50"`). Those nine amounts sum to exactly 19522.25. The cause is the amount validation in `lib/parse.awk`, not dedupe, sum, or the batch-file handling. No repository file was changed.

## Observations

1. **Undercount is fully explained by comma-formatted amounts (strongest evidence).** `logs/ingest-2026-11-30.log` has nine `is not a number` drops. Each one is an amount with a comma as thousands separator:
   - `logs/ingest-2026-11-30.log:166`: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `... row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611`: `... row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754`: `... row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025`: `... row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203`: `... row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `... row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605`: `... row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786`: `... row=78 dropped: amount "2,017.48" is not a number`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**.
   Bank minus ours: 1482913.27 − 1463391.02 = **19522.25**. The match is exact.

2. **The validation regex rejects the comma.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The only normalisation of the amount is trimming whitespace at `lib/parse.awk:5`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   Nothing removes thousands separators, so `1,204.50` fails the check and the row is dropped at line 15 with a WARN and `next`. The `;` FS is unaffected by commas, so the field split is fine.

3. **The run summary records the totals.** `logs/ingest-2026-11-30.log:2768`: `INFO  sum     total=1463391.02 records=48266`. This matches the reported `out/totals.txt` value. Line 2769 says `upload  out/totals.txt archived`.

4. **Pipeline wiring.** `bin/ingest.sh:11-15`:
   ```
   cat "$src"/*.csv \
     | awk -f "$here/lib/clean.awk" \
     | awk -f "$here/lib/parse.awk" 2>>"$log" \
     | awk -f "$here/lib/dedupe.awk" 2>>"$log" \
     | awk -f "$here/lib/sum.awk" > "$out/totals.txt"
   ```
   parse.awk runs before dedupe.awk, so dropped rows never reach dedupe or sum. Parse WARNs go to `$log` (the INGEST_LOG env var; defaults to stderr).

5. **Documented contract.** `README.md:7-10` says the rows are "cleaned, parsed and validated" and that "Transaction ids are unique across all batches." It also says `README.md:12` "The batch files are deleted after each run; the run log in `logs/` is kept." That explains why the batch files are gone and the log is the only evidence.

6. **Other drop reasons are present but do not explain the gap.** Each of these is logged at `WARN parse`:
   - `bad date ""` (about 25 occurrences, e.g. `logs/ingest-2026-11-30.log:15`, `:146`, `:157`)
   - `empty id` (about 6 occurrences, e.g. `:216`, `:386`)
   The logged lines do not include the amount for these rows, so their value is unknown. The exact 19522.25 match suggests the bank total does not include them, or that they carry no valid amount. This is not proven; see Open questions.

7. **Dedupe drops are logged but are not the cause here.** `logs/ingest-2026-11-30.log:16-18` and similar lines, e.g. `WARN  dedupe  id=TX-101286 dropped: duplicate id`. `lib/dedupe.awk:5-8` keeps the first occurrence of each id. The dedupe drops are consistent with the README's "mirror re-sends" story. Since the comma rows account for the whole gap, dedupe is unlikely to be at fault for this night.

8. **Cache and mirror noise.** The log has many `ERROR cache stale entry evicted` lines (e.g. `:19`, `:30`) and `WARN mirror timeout ... retrying` (e.g. `:36`). They are not in any repo script, and nothing I found links them to the total. Treat them as unrelated unless the fix shows otherwise.

## Hypotheses

- **H1 (the cause, high confidence):** `lib/parse.awk:14` rejects amounts with a thousands separator, so every such row is silently dropped from the total. Testing: after the fix, feed a batch containing `1,204.50` and confirm the row is accepted and counted. Alternatively, reconcile: run the fixed pipeline on any retained copy of a batch containing those rows.
- **Suggested fix location:** `lib/parse.awk`, next to the existing trim at line 5. Remove commas from the amount before the regex check at line 14, for example `gsub(/,/, "", amount)`. Keep the regex as-is so genuinely malformed amounts are still dropped. Do not change `sum.awk`, since it does correct arithmetic on the cleaned values.
- **H2 (less likely, needs a check):** The `bad date ""` and `empty id` drops could also be wrong. If those rows are real transactions, the bank total would include them. The exact 19522.25 match argues against that for this night. Testing needs the batch files or the bank statement line items.

## Open questions

- Are the `bad date ""` and `empty id` rows legitimate transactions? The log does not record their amounts, and the batch files are deleted, so this cannot be settled from the log alone.
- Are there other formats the bank might use (for example, a comma as decimal separator, currency symbols, or a leading `+`)? The log only shows thousands separators in the dropped rows. Nothing in the log shows the decimal-comma case.
- Would a fix change past numbers? The fix only affects future runs. The 2026-11-30 total can be corrected by hand: 1463391.02 + 19522.25 = 1482913.27, which matches the bank.

## Where to look first

1. `lib/parse.awk:5` and `lib/parse.awk:14`. These hold the trim and the amount regex that cause the drop.
2. `logs/ingest-2026-11-30.log:2768` for the run total, and the nine `amount "...,..." is not a number` lines listed above.
3. `bin/ingest.sh:11-15` for pipeline order (parse runs before dedupe and sum).
4. `README.md:7-12` for the documented contract and why only the log survives.

## Not examined

- Batch files: they were deleted per `README.md:12`, so none exist in the repo.
- `.git` history: there is a single commit, `91e7a40 task t1_needle`, so there is no earlier version to diff against.
- Full log body beyond the grep results: I searched for WARN/ERROR lines, the amount drops and the summary. I did not read all 2,500+ lines. The DEBUG fetch/chunk/gc lines and the mirror and cache noise were not analysed further.
- Whether a fixed `parse.awk` produces the bank's exact total: this would need the original batch files, which are gone, so it was not tested. I checked it by arithmetic on the logged values only.
- No commands were run beyond file reads and searches. I did not execute `bin/ingest.sh` or any awk script.
