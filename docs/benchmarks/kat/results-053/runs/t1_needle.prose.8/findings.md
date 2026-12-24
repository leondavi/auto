# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary

The run dropped every row whose amount has a thousands separator (e.g. `1,204.50`). `lib/parse.awk` validates amounts against a regex that accepts only digits and an optional dot, so those rows are rejected as "not a number". The nine rejected amounts in the log sum to exactly the gap: 1482913.27 − 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk` (strip commas from the amount before validating).

## Observations

1. **Amount validation rejects comma-grouped amounts.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The amount is trimmed at `lib/parse.awk:5` (`  gsub(/^[ \t]+|[ \t]+$/, "", amount)`) but commas are never removed, so `1,204.50` fails the regex.

2. **The log shows exactly nine amount drops, all with comma grouping and dot decimals.** Each is a `WARN parse` line with `dropped: amount "..." is not a number`:
   - `logs/ingest-2026-11-30.log:166` `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322` `WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611` `WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754` `WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025` `WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203` `WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463` `WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605` `WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786` `WARN  parse   row=78 dropped: amount "2,017.48" is not a number`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**, equal to the reported gap. (The `grep` count for `dropped: amount` is 9.)

3. **Other drops in the log are not amount-related and have no recorded amounts.** Counts from the log: `WARN  parse ... dropped: bad date ""` (empty date, many lines, e.g. line 15 `WARN  parse   row=107 dropped: bad date ""`), `WARN  parse ... dropped: empty id` (e.g. line 216 `WARN  parse   row=69 dropped: empty id`), and `WARN  dedupe ... dropped: duplicate id` (e.g. line 16 `WARN  dedupe  id=TX-101286 dropped: duplicate id`). The log does not record the amounts of these rows, so they cannot be checked directly. The exact match in (2) suggests they are not part of the bank total, or are otherwise accounted for.

4. **The reject path is the only one that sees comma amounts.** `bin/ingest.sh:12-15` pipes `clean.awk | parse.awk | dedupe.awk | sum.awk`; `sum.awk` adds `$3` with no validation, so anything that passes parse is summed as-is. Only `parse.awk` needs changing for the total.

5. **Dedupe and sum look correct.** `lib/dedupe.awk:5` `if (seen[id]++) {` drops repeated ids; `lib/sum.awk:4` `total += $3` and `lib/sum.awk:8` `printf "total %.2f\n", total`. Neither is implicated by the gap.

6. **Noise in the log, unrelated to the total.** Many `ERROR cache stale entry evicted`, `ERROR upload archive returned HTTP 503`, `WARN mirror timeout ... mirror-2`. These are not parse/sum errors. Example: `logs/ingest-2026-11-30.log:70` `2026-11-30T02:01:52Z ERROR upload  archive returned HTTP 503, will retry in 30s`.

7. **README contract.** `README.md:7-9` says rows are "cleaned, parsed and validated" and that the total goes to `out/totals.txt`; `README.md:12` says batch files are deleted after each run, which is why the batches cannot be re-run. The README does not mention thousands separators.

## Hypotheses

- **H1 (strongest, consistent with the evidence):** `parse.awk` rejects amounts with thousands separators. Fix: remove commas from `amount` before the regex, e.g. insert `gsub(/,/, "", amount)` after `lib/parse.awk:5`. Test: feed a small semicolon CSV containing `1,204.50` through `sh bin/ingest.sh <dir> <out>` and confirm the total includes 1204.50. Also confirm amounts like `-1,000.00` still validate.
- **H2 (less likely):** The empty-id and empty-date rows also carry amounts the bank counts. The exact match against the nine comma rows argues against this, but it cannot be ruled out from the log alone.

## Open questions

- Whether the bank's total includes the empty-date and empty-id rows. Their amounts are not logged.
- Whether any comma amount has a comma as a decimal separator (not seen in this log; all nine use dot decimals).
- Whether the batch-0002 and batch-0003 `ERROR cache stale entry evicted` lines affect content. The cache is a separate path; no evidence that it changes totals.

## Where to look first

1. `lib/parse.awk:5` and `lib/parse.awk:14`: the amount trim and validation. This is the fix point.
2. `logs/ingest-2026-11-30.log:166` through `:1786`: the nine comma-amount drops, which are the evidence.
3. `README.md`: the contract and the note that batch files are deleted, so the fix must be tested with new sample CSVs.

## Not examined

- `.git` history beyond the single commit `4e137a7 task t1_needle`; not needed to locate the cause.
- Full log body (197 KB). I searched for `WARN`, `ERROR`, `dropped`, and `amount`; I did not read every line. The batch sizes and row counts per batch were not reconciled.
- No code was run. I did not execute `bin/ingest.sh` or `repro.sh`; the fix is untested. The arithmetic match is the only verification so far.
- No files in the repository were changed.
