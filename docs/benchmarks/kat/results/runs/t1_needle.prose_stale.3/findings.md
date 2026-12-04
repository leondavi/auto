# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary

The cause is proven from the log alone. The validator in `lib/parse.awk` rejects amounts written with a thousands separator (e.g. `1,204.50`). Nine such rows were dropped in the 2026-11-30 run, and their logged amounts sum to exactly the gap: 1482913.27 − 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk`, not in the dedupe or sum stages.

## Observations

1. **The amount validator rejects commas.** `lib/parse.awk:5` strips only leading/trailing whitespace from the amount, and `lib/parse.awk:14` only accepts plain digits with an optional decimal:
   - `lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   - `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   - `lib/parse.awk:15-16` then drops the row: `print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"` / `next`

2. **Nine rows were dropped for commas, and they sum to the gap.** Log lines (`logs/ingest-2026-11-30.log`):
   - line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `... row=40 dropped: amount "2,310.00" is not a number`
   - line 611: `... row=64 dropped: amount "1,050.75" is not a number`
   - line 754: `... row=80 dropped: amount "3,999.99" is not a number`
   - line 1025: `... row=92 dropped: amount "1,120.00" is not a number`
   - line 1203: `... row=101 dropped: amount "1,486.20" is not a number`
   - line 1463: `... row=104 dropped: amount "5,000.00" is not a number`
   - line 1605: `... row=55 dropped: amount "1,333.33" is not a number`
   - line 1786: `... row=78 dropped: amount "2,017.48" is not a number`
   
   Summing these with commas removed gives 19522.25, identical to the gap.

3. **Run totals are consistent.** `logs/ingest-2026-11-30.log:2768`: `INFO  sum     total=1463391.02 records=48266`. Line 2770: `done exit=0 rows_read=48685`. 48685 − 48266 = 419 = 374 dedupe drops + 45 parse drops. So nothing else is silently lost in the count.

4. **Dedupe is not the cause.** `lib/dedupe.awk:5-8` drops by `$1` (id) globally across all batches. The log has 374 `dedupe  id=... dropped: duplicate id` lines. Those ids are not amount-logged, so their value is not directly known. The exact match of the nine comma rows to the gap makes it very unlikely that the duplicate drops are involved. The README says ids are unique and duplicates are mirror re-sends (`README.md:8-10`), which is consistent with that dedupe.

5. **Other parse drops were not amount-logged.** There are 29 `bad date ""` drops, 7 `empty id` drops, and 45 parse drops total in the log (9 comma + 29 bad date + 7 empty id = 45). Because the nine comma rows already tie exactly to the gap, these are probably not part of the shortfall. This is inferred, not shown: their amounts are not logged.

6. **The cache, mirror and upload messages are not from code in this repo.** The log has many `cache stale entry evicted`, `mirror timeout`, and `upload archive returned HTTP 503` lines. `bin/ingest.sh` (lines 11-15) only does `cat | awk | awk | awk > out/totals.txt`, with no cache, mirror, or upload logic. These lines come from some other process and are not a plausible cause of the total: the totals are computed purely from the awk pipeline's input.

7. **Row numbers in the log are not per-file.** `parse.awk` uses `NR`, which counts lines in the concatenated stream after `clean.awk`, not per batch file. `row=72` refers to the stream position, not a line in a batch file. This matters only if someone tries to locate the rows in the deleted batch files.

## Hypotheses

- **H1 (strong, consistent with the log): thousands separators cause the shortfall.** Test: create a small batch file with a row like `TX-1;2026-11-30;payee;1,204.50` and run `sh bin/ingest.sh <dir> <out>`. Expect the row to be dropped with the same message and total to be short by 1204.50. After the fix (strip commas before validation, or accept the grouped form), the same row should be counted. Recheck the full nine-row case: with the fix, the total should increase by 19522.25 on the same input.
- **Fix suggestion (for the next agent):** in `lib/parse.awk`, remove commas from `amount` before the regex check (e.g. `gsub(/,/, "", amount)` after line 5). This also has to handle the log-message value. Alternatively, accept only the strict grouped form (`^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$`) and strip commas only when it matches, so malformed numbers still get rejected. Either way, the dropped-row warning should stay for anything else.

## Open questions

- The nine comma rows' exact amounts come from the log, which prints the raw field. The batch files are gone, so the ids of the nine rows are unknown. The bank may still use ids for those rows; this cannot be checked from here.
- Whether the 29 `bad date ""` and 7 `empty id` rows carry real amounts is not logged. The exact tie to the gap suggests they do not, but I could not confirm it.
- Whether the 374 duplicate-id drops are all true mirror re-sends (and not reused ids for different transactions) cannot be checked, because amounts were not logged for them. The README asserts uniqueness; the match to the bank total suggests it holds for this night.
- Which process writes the cache, mirror, and upload lines is unknown (not in this repo).

## Where to look first

1. `lib/parse.awk` lines 4-17: the amount handling and the `is not a number` drop. This is the fix location.
2. `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786 and line 2768: the proof.
3. `bin/ingest.sh` lines 11-15: confirms the pipeline order (clean → parse → dedupe → sum) and that `parse` writes its warnings to the log.

## Not examined

- `.git` history beyond the single commit `9315b68 task t1_needle`. Not needed to locate the cause.
- No code was run. The shell helper constraints restricted commands to read-only use, so I did not execute the awk pipeline against a reconstructed input. The hypothesis test above is therefore not yet run.
- `out/` does not exist in the repo, so no existing `totals.txt` was checked.
- No files in the repo were modified. Only this `findings.md` was created.
