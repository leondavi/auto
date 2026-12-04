# Findings: 2026-11-30 ledger undercount

## Summary

The run undercounted by exactly **19522.25** (1482913.27 − 1463391.02). The log shows nine rows dropped by `lib/parse.awk` because their amount contains a thousands separator (e.g. `1,204.50`); those nine amounts sum to exactly 19522.25. The cause is in the amount validation in `lib/parse.awk`, not in dedupe or sum. No repository file was changed.

## Observations

1. **The nine dropped amounts reconcile the difference exactly.** `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786 each read `WARN  parse   row=N dropped: amount "X" is not a number`, with X = 1,204.50 / 2,310.00 / 1,050.75 / 3,999.99 / 1,120.00 / 1,486.20 / 5,000.00 / 1,333.33 / 2,017.48. Summed with the commas removed: **19522.25**, which equals the bank diff. (Checked with awk over the log.)

2. The validation rule that rejects them, `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   It does not allow `,` thousands separators. The trim on `lib/parse.awk:5` (`gsub(/^[ \t]+|[ \t]+$/, "", amount)`) does not remove them. The warning is at `lib/parse.awk:15`, and the row is then dropped by `next` on `lib/parse.awk:16`.

3. **The drop is logged but not surfaced in the output.** `bin/ingest.sh:13-15` sends parse/dedupe warnings to `$log` (stderr or `INGEST_LOG`), and `bin/ingest.sh:15` writes only `$out/totals.txt`. `lib/sum.awk:8-9` prints just `total` and `records`. Nothing marks the run as incomplete, and the exit status is 0 (log line 2770: `done    exit=0 rows_read=48685`).

4. **Counts reconcile.** Log totals: `sum total=1463391.02 records=48266` (line 2768), `progress 260/260 batches, 48266 rows accepted so far`. Summing the per-batch `accepted=` / `dropped=` values gives accepted 48266 and dropped 419, and 48266 + 419 = 48685 = `rows_read`. Drop breakdown in the log: 374 `WARN  dedupe` lines, 29 `bad date ""`, 7 `empty id`, 9 non-numeric amounts. 374 + 29 + 7 + 9 = 419.

5. **Dedupe and sum look correct, given the reconciliation.** `lib/dedupe.awk:5` (`if (seen[id]++)`) and `lib/sum.awk:4` (`total += $3`) are straightforward. The 374 dedupe drops and the 36 bad-date/empty-id drops do not change the 19522.25 gap, so they are most likely excluded from the bank total as well. This is inferred from the exact match, not verified against the bank's row list.

6. **The log is not what the current script emits.** The log has per-batch lines (`fetch batch=0001`, `parse batch=0001 accepted=213`, `cache miss key=...`, `upload ... archive`, `mirror timeout`). `bin/ingest.sh` runs one `cat "$src"/*.csv | awk ...` pipeline and has no batch concept. The log's `row=N` values stay below each batch's size (e.g. row=146 in a ~150-row batch), while `parse.awk`'s `NR` would be cumulative across the concatenated stream. So the run that produced this log likely used a different (per-batch) ingest, or a wrapper, not the code now in `bin/ingest.sh`.

7. **Noise, likely unrelated to the count:** 43 `ERROR cache stale entry evicted` lines for earlier batches (e.g. line 19), 46 `ERROR upload archive returned HTTP 503` lines, 49 `WARN mirror timeout` lines. None of them drops a row. The 503s may explain why batch files were not kept, but this is not confirmed.

## Hypotheses

- **H1 (strong, matches the numbers):** thousands-separated amounts (`1,204.50`) fail `parse.awk:14` and are dropped. A fix belongs in `lib/parse.awk`: strip thousands commas from `amount` before the regex (for example, `gsub(/,/, "", amount)` after the trim on line 5), or accept an explicit `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` form and normalise it. Decide whether a comma can ever be a decimal separator in these files; the log shows only comma-thousands.
- **Test:** build a small batch directory with a header, a few normal rows, and rows with `"1,204.50"`-style amounts. Run `sh bin/ingest.sh <dir> <outdir>` and check `totals.txt`. Before the fix, the comma rows should appear as `WARN parse ... is not a number` and be missing from the total. After the fix, the total should equal the sum of all amounts.
- **H2 (secondary):** the run should fail or report dropped amounts, rather than exit 0 with a silently low total. This is a design change, not the cause.

## Open questions

- Whether the 29 `bad date ""` and 7 `empty id` rows carry amounts that should be counted. They are not in the log, and the exact match suggests they are not in the bank's figure, but this is not proven.
- Which code produced the log. The per-batch format and the `row=` numbering do not match `bin/ingest.sh` as written, so the fix may need to target that other code.
- Whether the 374 dedupe drops are true mirror re-sends, or distinct transactions that reused an id (the README says ids are unique). The bank's total suggests re-sends, but the batch files are gone.
- Whether the bank counts the nine rows with a comma amount at face value (positive) and how negative amounts with commas (`-1,000.00`) are formatted. The regex fix should handle a leading `-`.

## Where to look first

1. `lib/parse.awk` lines 4–5 and 14–16: the amount normalisation and the regex that rejects comma amounts. This is the fix location.
2. `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786: the nine dropped amounts.
3. `bin/ingest.sh` lines 11–15: the pipeline and where warnings go. Relevant to making drops visible.
4. `lib/sum.awk` and `lib/dedupe.awk`: checked, not implicated.

## Not examined

- `lib/clean.awk`: read, not analysed in depth. It strips CR and header lines, and no drop in the log comes from it.
- Batch CSV contents: deleted, so the bad-date and empty-id rows and the dedupe ids cannot be checked against source.
- Any test or `repro.sh`: none exists in the repo. Shell commands beyond the allowed patterns were refused, so I used only read commands and one awk program over the log.
- The mirror, cache and upload errors: their effect on data is not established. I did not trace them.
