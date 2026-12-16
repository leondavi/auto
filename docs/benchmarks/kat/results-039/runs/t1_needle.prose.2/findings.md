# Findings: 2026-11-30 ledger undercount

## Summary

The run undercounted because `lib/parse.awk` rejects every amount written with a thousands separator (e.g. `1,204.50`) and drops the row, and nothing in the pipeline fails on it. The nine dropped amounts sum to exactly 19522.25, which is the gap between the bank (1482913.27) and `out/totals.txt` (1463391.02). The fix belongs in the amount normalization/validation in `lib/parse.awk` (or `lib/clean.awk`), not in `sum.awk`.

## Observations

Most important first.

1. **Validation regex rejects commas in amounts.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   Only plain digits with an optional decimal part pass. No step strips `,` from the amount first (`lib/parse.awk:5` only trims spaces/tabs: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`).

2. **The dropped rows are exactly the comma-formatted amounts.** `logs/ingest-2026-11-30.log`, the only "is not a number" warnings (9 in total):
   - line 166: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `... row=40 dropped: amount "2,310.00" is not a number`
   - line 611: `... row=64 dropped: amount "1,050.75" is not a number`
   - line 754: `... row=80 dropped: amount "3,999.99" is not a number`
   - line 1025: `... row=92 dropped: amount "1,120.00" is not a number`
   - line 1203: `... row=101 dropped: amount "1,486.20" is not a number`
   - line 1463: `... row=104 dropped: amount "5,000.00" is not a number`
   - line 1605: `... row=55 dropped: amount "1,333.33" is not a number`
   - line 1786: `... row=78 dropped: amount "2,017.48" is not a number`
   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25** = 1482913.27 − 1463391.02.

3. **The run reported success.** `logs/ingest-2026-11-30.log:2768-2770`:
   - `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   - `2026-11-30T03:11:41Z INFO  upload  out/totals.txt archived`
   - `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   Row accounting: 48685 read − 45 parse drops − 374 dedupe drops = 48266 records. So the 45 parse drops are the only unaccounted loss and no check flags them. The `sum.awk` stage just sums what it gets.

4. **Other parse drops are not the cause.** The other 36 parse warnings are `bad date ""` (empty date) and `empty id`, all with empty values. None are non-empty bad dates, and none are amounts other than the 9 above. They are small and do not add to the gap.

5. **Dedupe is by id only.** `lib/dedupe.awk:4-5`:
   `  id = $1`
   `  if (seen[id]++) {`
   374 `WARN  dedupe` lines are logged (e.g. line 16: `WARN  dedupe  id=TX-101286 dropped: duplicate id`). The README says the bank mirror re-sends rows, so this is intended. These drops push the total down, but the bank figure is higher, so dedupe does not explain the undercount.

6. **Noise, probably unrelated.** The log has `ERROR cache stale entry evicted` (e.g. line 19, 30) and `ERROR upload archive returned HTTP 503, will retry in 30s` (line 70). They do not appear in the arithmetic.

7. **Pipeline wiring.** `bin/ingest.sh:11-15` runs `cat "$src"/*.csv | clean.awk | parse.awk 2>>"$log" | dedupe.awk 2>>"$log" | sum.awk > "$out/totals.txt"`. Note that `parse.awk` stderr goes to the log only when `INGEST_LOG` is set (`bin/ingest.sh:9`, default `/dev/stderr`).

## Hypotheses

- **H1 (strong, consistent with all evidence):** amounts with thousands separators are rejected by the regex in `lib/parse.awk:14` and silently dropped (warned, not failed). Fix: strip `,` from `amount` before the regex (e.g. `gsub(/,/, "", amount)` next to the existing trim at `lib/parse.awk:5`), or normalize in `lib/clean.awk`. Test: a fixture with `1,204.50;` in one row should be accepted and the sum should include it.
- **H2 (process, not the arithmetic cause):** no check fails the run when parse drops rows, so exit=0 hides the loss. A fix should also make a non-zero parse-drop count visible or fail the run. Test: run the pipeline on a batch with a bad row and confirm the outcome.

## Open questions

- Whether the 374 dedupe drops are all true mirror re-sends. The log does not carry amounts, so I could not check whether any duplicate id had a different amount. The batch files are gone, so this cannot be checked from the log.
- Whether the bank's 1482913.27 counts exactly the same 48266+45 records. The match to 19522.25 is exact, which strongly suggests the 9 rows are the whole gap, but I did not reconcile the bank's record count, which I do not have.
- Whether other batches or other nights have comma-formatted amounts that also get dropped. Only this night's log was available.

## Where to look first

1. `lib/parse.awk:5` and `lib/parse.awk:14`: where amounts are trimmed and where the numeric regex rejects `,`. This is the fix location.
2. `logs/ingest-2026-11-30.log:166-1786` (the nine `is not a number` lines) and `:2768-2770` (final total and row accounting).
3. `bin/ingest.sh:11-15`: the pipeline; `parse.awk` is the stage that drops rows, and nothing downstream checks the drop count.
4. `lib/dedupe.awk:4-5`: id-only dedupe. Read it to understand the 374 drops, but it is not the undercount cause.

## Not examined

- Full log beyond the grep hits (about 2770 lines). I looked at the first 25 lines, the warning and error lines, and the final summary. I did not read every batch's line-by-line detail, because the warning and summary lines account for the whole gap exactly.
- `clean.awk` beyond the file read. It only strips CRs, header lines and blank lines, so it does not touch commas.
- Git history: the repo has a single commit (`d3fb31c task t1_needle`), so there is no history to inspect.
- No files in the repository were changed.
