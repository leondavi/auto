# Findings: 2026-11-30 ledger total short by 19522.25

## Summary

The cause is in `lib/parse.awk`: it rejects any amount containing a thousands separator (e.g. `1,204.50`), so 9 valid transactions are dropped before the sum. The 9 rejected amounts add up exactly to the gap (1482913.27 − 1463391.02 = 19522.25). The fix belongs in `lib/parse.awk` (strip commas from the amount before validating), not in dedupe.

## Observations

1. **Log summary line matches the reported total.** `logs/ingest-2026-11-30.log:2768`:
   `INFO  sum     total=1463391.02 records=48266`
   and `logs/ingest-2026-11-30.log:2770`: `INFO  done    exit=0 rows_read=48685`.
   So 48685 − 48266 = 419 rows were dropped in total.

2. **The 419 dropped rows are exactly the logged WARN lines.** 374 are `dropped: duplicate id` (dedupe) and 45 are `WARN  parse` (parse). 374 + 45 = 419.

3. **The parse rejections that involve amounts are all thousands-separator amounts.** 9 lines, all `WARN  parse`:
   - `logs/ingest-2026-11-30.log:166` `amount "1,204.50"`
   - `logs/ingest-2026-11-30.log:322` `amount "2,310.00"`
   - `logs/ingest-2026-11-30.log:611` `amount "1,050.75"`
   - `logs/ingest-2026-11-30.log:754` `amount "3,999.99"`
   - `logs/ingest-2026-11-30.log:1025` `amount "1,120.00"`
   - `logs/ingest-2026-11-30.log:1203` `amount "1,486.20"`
   - `logs/ingest-2026-11-30.log:1463` `amount "5,000.00"`
   - `logs/ingest-2026-11-30.log:1605` `amount "1,333.33"`
   - `logs/ingest-2026-11-30.log:1786` `amount "2,017.48"`

   Their sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**, which equals the bank-vs-total gap exactly (1482913.27 − 1463391.02).

4. **The rejecting code.** `lib/parse.awk:5`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   and `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The regex has no allowance for `,`, and nothing strips commas. So `1,204.50` fails validation and is dropped with the WARN at line 15.

5. **Dedupe is consistent with the bank total.** `lib/dedupe.awk:5`: `  if (seen[id]++) {`. Dedupe drops 374 rows, but those rows are not part of the gap (the gap equals the comma-amount rows alone). This suggests the bank total also excludes re-sent duplicates, so dedupe is probably correct.

6. **Other parse drops.** `WARN parse` lines also include `bad date ""` (e.g. `logs/ingest-2026-11-30.log:15`, `:146`) and `empty id` (e.g. `:216`). These rows have no amount logged, so their value is unknown. The exact match in observation 3 suggests they are not part of the gap, but this is not proven.

7. **Pipeline.** `bin/ingest.sh:11-15` runs clean → parse → dedupe → sum. Parse's stderr goes to `$log`, and dedupe's too. The sum writes to `$out/totals.txt`.

8. **Documentation.** `README.md:7-10` says rows are "cleaned, parsed and validated, duplicates ... are dropped by transaction id". It does not mention amount formats. `README.md:10`: "Transaction ids are unique across all batches."

9. **Noise, probably unrelated.** The log also has `ERROR upload archive returned HTTP 503, will retry in 30s` (many times, e.g. line 70), `ERROR cache stale entry evicted` (e.g. line 19), and `WARN mirror timeout ... retrying` (e.g. line 36). The run still ended `exit=0` and the upload was archived (line 2769), so these do not explain the gap.

## Hypotheses

- **H1 (strong, matches exactly):** Thousands-separated amounts are rejected by `lib/parse.awk:14`, dropping 19522.25 in value across 9 transactions. Test: add comma stripping in `lib/parse.awk` (e.g. `gsub(/,/, "", amount)` after line 5) and check that the 9 amounts are accepted, that the regex still rejects junk, and that a run over the same input would produce 1482913.27 (if the batch files are recoverable; they are deleted per README.md:12).
- **H2 (weaker):** The bad-date and empty-id rows also carry real amounts. The exact sum match argues against this, but a test would need their amounts. The log does not contain them.

## Open questions

- The batch files are deleted (`README.md:12`), so the 9 rows' ids and payees cannot be confirmed from source. The evidence is the arithmetic match, not the rows themselves.
- The log does not record the amounts of the bad-date or empty-id rows, so their contribution is not directly known.
- Whether the bank's ids for the 374 duplicate rows are true re-sends (the README says so). The gap matching the amount-only drops suggests yes.
- Log `DEBUG fetch` chunk byte counts do not match the `bytes=` value on the `INFO fetch` line (e.g. batch 0001: `bytes=8981` vs chunks 5140 + 5677 at lines 1–3). Not investigated further; it does not affect the total based on the arithmetic above.

## Where to look first

1. `lib/parse.awk` lines 4–5 and 14: the amount is extracted, trimmed, then validated with a regex that disallows commas. This is where the fix belongs.
2. `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786: the nine rejected amounts.
3. `lib/dedupe.awk` line 5: confirmed as not the cause; do not change it for this bug.

## Not examined

- No tests exist in the repo (the file listing shows only `bin/`, `lib/`, `README.md`, `logs/`), so I could not run a test suite.
- I did not run the pipeline. The batch input is deleted, so reproduction is not possible from the repo; the check is arithmetic on the log.
- I did not examine `.git` history beyond the single commit `25ecd22 task t1_needle`.
- I did not inspect the cache, mirror, or upload code paths (none exist in the repo; the messages are logged only).
