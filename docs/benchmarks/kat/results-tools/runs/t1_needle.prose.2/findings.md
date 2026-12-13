# Findings: 2026-11-30 ledger under-count

## Summary

The run total 1463391.02 is short of the bank's 1482913.27 by exactly 19522.25. The cause is `lib/parse.awk`, which rejects amounts written with thousands separators (for example `1,204.50`) and drops those rows instead of normalising them. The nine rows dropped for this reason in the log sum to exactly 19522.25. The fix belongs in `lib/parse.awk`.

## Observations

1. **The gap equals the sum of the rejected comma-formatted amounts.** The log has nine `amount ... is not a number` drops. Their amounts sum to 19522.25, which matches 1482913.27 − 1463391.02 to the cent.
   - `logs/ingest-2026-11-30.log:166` `WARN  parse   row=72 dropped: amount "1,204.50" is not a number` (1204.50)
   - `logs/ingest-2026-11-30.log:322` `WARN  parse   row=40 dropped: amount "2,310.00" is not a number` (2310.00)
   - `logs/ingest-2026-11-30.log:611` `WARN  parse   row=64 dropped: amount "1,050.75" is not a number` (1050.75)
   - `logs/ingest-2026-11-30.log:754` `WARN  parse   row=80 dropped: amount "3,999.99" is not a number` (3999.99)
   - `logs/ingest-2026-11-30.log:1025` `WARN  parse   row=92 dropped: amount "1,120.00" is not a number` (1120.00)
   - `logs/ingest-2026-11-30.log:1203` `WARN  parse   row=101 dropped: amount "1,486.20" is not a number` (1486.20)
   - `logs/ingest-2026-11-30.log:1463` `WARN  parse   row=104 dropped: amount "5,000.00" is not a number` (5000.00)
   - `logs/ingest-2026-11-30.log:1605` `WARN  parse   row=55 dropped: amount "1,333.33" is not a number` (1333.33)
   - `logs/ingest-2026-11-30.log:1786` `WARN  parse   row=78 dropped: amount "2,017.48" is not a number` (2017.48)

2. **The rejecting rule is the amount regex.** It has no step that strips commas before validating.
   - `lib/parse.awk:5` `  gsub(/^[ \t]+|[ \t]+$/, "", amount)` trims whitespace only.
   - `lib/parse.awk:14` `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` rejects any comma.

3. **The final totals.** These lines show the run completed with exit 0, so nothing failed loudly.
   - `logs/ingest-2026-11-30.log:2768` `INFO  sum     total=1463391.02 records=48266`
   - `logs/ingest-2026-11-30.log:2770` `INFO  done    exit=0 rows_read=48685`
   - 48685 rows read, 48266 accepted, so 419 rows were dropped. The 419 are the sum of parse drops (bad date, empty id, comma amounts) and dedupe drops. I did not count the dedupe drops separately.

4. **The total is computed with the rejected rows gone.** The pipeline in `bin/ingest.sh:11-15` feeds each row through `parse.awk`, and rejected rows never reach `sum.awk`. Stderr from parse goes to the log (`bin/ingest.sh:13`), which is why the warnings appear there.
   - `bin/ingest.sh:13` `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`

5. **Dedupe is not the cause.** The README says transaction ids are unique across batches and that duplicates are mirror re-sends (`README.md:8-10`). Dedupe drops are logged as `WARN  dedupe ... duplicate id` and are expected.
   - `lib/dedupe.awk:5` `  if (seen[id]++) {`

6. **Other noise that does not match the gap.** These are present but do not explain the amount.
   - `ERROR cache stale entry evicted` lines, for example `logs/ingest-2026-11-30.log:19`.
   - `ERROR upload archive returned HTTP 503` lines, for example `logs/ingest-2026-11-30.log:70`.
   - `WARN mirror timeout` lines, for example `logs/ingest-2026-11-30.log:36`.

## Hypotheses

- **Main (strong, consistent with the evidence):** comma thousands separators in the amount field are rejected by `lib/parse.awk:14` and the rows are silently lost from the total. Fix: strip commas from `amount` before the regex check, for example `gsub(/,/, "", amount)` after line 5 in `lib/parse.awk`. Test: rerun the batch of 2026-11-30 if it becomes available; otherwise make a small CSV containing `1,204.50` and check it is summed as 1204.50.
- **Secondary, unverified:** the `bad date ""` and `empty id` drops also remove rows. Their amounts are not logged, so I cannot confirm they are excluded from the bank's total. Because the comma rows alone match the gap to the cent, these are probably correctly excluded, but this is inference.

## Open questions

- Does the bank treat the rows with empty dates or empty ids as real transactions? The log does not show their amounts. If the bank counts them, the gap would be larger than 19522.25, which it is not, so they are most likely genuinely invalid rows.
- Are there other amount formats (negative with commas, currency symbols, spaces) that also get rejected? The log shows only the comma form.
- Should `records=` be compared with the bank's transaction count? I did not have the bank's count.
- The batch files are deleted, so the raw CSVs cannot be checked directly.

## Where to look first

- `lib/parse.awk` (lines 4, 5, 14): the amount is validated with no comma handling. This is where the fix belongs.
- `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786: the rejected rows and their amounts.
- `bin/ingest.sh` lines 11-15: confirms rejected rows are dropped before summing and only logged.

## Not examined

- `lib/clean.awk` and `lib/sum.awk` were read but not tested. `sum.awk` uses `%.2f` on a floating total, which is fine for this magnitude.
- I did not run the pipeline or reproduce it. The conclusion rests on reading the code and reconciling the log numbers.
- The middle of the log (lines 505–2767) was not read line by line. I grepped for every ERROR, progress, parse warning and summary line, so the parse drops are complete, but the individual batch-level details were not checked.
- `.git` history was not inspected.
