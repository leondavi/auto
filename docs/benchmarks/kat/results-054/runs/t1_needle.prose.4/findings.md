# Findings: 2026-11-30 ingest undercount

## Summary

The run undercounted by exactly 19522.25 (bank 1482913.27 − ours 1463391.02). The cause is in `lib/parse.awk`: amounts written with thousands separators (e.g. `1,204.50`) fail the numeric regex and are silently dropped (logged as WARN, run still exits 0). The nine such rows in the log sum to exactly 19522.25. No code has been changed.

## Observations

Most important first.

1. **The gap equals the nine comma-amount drops, to the cent.** The log contains exactly 9 lines `dropped: amount "…" is not a number`. Their values sum to 19522.25, which equals 1482913.27 − 1463391.02.
   - `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `…WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611`: `…WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754`: `…WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025`: `…WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203`: `…WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `…WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605`: `…WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786`: `…WARN  parse   row=78 dropped: amount "2,017.48" is not a number`
   - Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25.

2. **The run summary shows the total that was written.** `logs/ingest-2026-11-30.log:2768`: `INFO  sum     total=1463391.02 records=48266`. Line 2770: `INFO  done    exit=0 rows_read=48685`. Line 2769: `INFO  upload  out/totals.txt archived`.

3. **Every row read is accounted for.** 48685 read − 48266 summed = 419 dropped. The log drops are 9 (not a number) + 374 (dedupe) + 36 (bad date / empty id) = 419. So the loss is entirely in the drop stages, with no silent loss elsewhere.

4. **The amount validator rejects commas.** `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The only normalisation is whitespace trimming on `lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`. Nothing removes thousands separators.
   The drop itself is at `lib/parse.awk:15-16`, which warns and `next`s.

5. **The pipeline exits 0 despite drops.** `bin/ingest.sh:13` and `:14` send parse/dedupe stderr into the log (`2>>"$log"`), and nothing checks the drop count. `bin/ingest.sh:4` has `set -eu`, but a dropped row is not an error, so the run looks healthy.

6. **The README states the input contract.** `README.md:7-8`: `Every *.csv in the batch folder is semicolon-separated (id;date;payee;amount, one header line).` Line 10: `Transaction ids are unique across all batches.`
   The README does not say whether amounts may contain thousands separators.

7. **Dedupe drops 374 rows.** `lib/dedupe.awk:5` drops by id alone (`if (seen[id]++) {`). These rows are logged as `WARN  dedupe  id=… dropped: duplicate id`, e.g. `logs/ingest-2026-11-30.log:16-18`. The count is 374.

## Hypotheses

- **H1 (most likely, strongly supported):** the bank's batch files contain some amounts written as `1,204.50` (comma as thousands separator, dot as decimal). `parse.awk` rejects them, so they are missing from the total. The reconciliation to the cent supports this.
  - Test: once batch files are available, count rows matching `;[0-9]{1,3}(,[0-9]{3})+\.[0-9]{2}$` in the CSVs; expect 9 for this night.
  - Test (no data needed): feed a synthetic CSV row with `1,204.50` through `sh bin/ingest.sh` and confirm it is dropped (current behaviour), then after a fix confirm it is counted as 1204.50.
- **H2 (less likely, unverified):** the 36 bad-date / empty-id rows and 374 dedupe rows are correctly excluded. The exact match suggests the bank total also excludes them, since including any of them would change the gap. This is an inference, not proven: their amounts are not logged.

## Open questions

- Is the thousands-separator format a bank-side convention only in some files, or in all? Do any amounts use European format (`1.204,50`)? A naive comma strip would mis-parse European decimals, so the fix must know the format.
- Do the 36 bad-date/empty-id rows and their amounts need recovery? Their amounts are not in the log, so they cannot be recovered from it; they would need the bank statement or the batch files.
- Are the 374 dedupe drops correct? Bank says mirror re-sends are duplicates, so likely yes, but the log does not show amounts for them.
- The batch files are deleted (README line 12), so the log is the only evidence. The original nine rows' exact text is only as shown in the log.

## Where to look first

1. `lib/parse.awk` lines 5 and 14: where the amount is normalised and validated. This is where the fix belongs. Strip thousands separators (`,`) from the amount before the regex, and decide what to do with other formats. Consider failing or aggregating loudly when rows are dropped instead of only warning.
2. `logs/ingest-2026-11-30.log:2768-2770`: the total, record count, and rows read.
3. `bin/ingest.sh:4` and `:13`: no check on drop counts; exit status is 0 even when money is dropped.
4. `README.md:7-10`: input contract to update to describe the amount format.

## Not examined

- **Mirror timeouts, upload HTTP 503 retries, and cache "stale entry evicted" errors** (many lines in the log, e.g. `:36`, `:70`, `:19`). These come from a wrapper that is not in this repo. They appear to be retried and the record counts reconcile, so I judged them not causal for the total. Not verified in depth.
- **Batch-level counts** (`parse batch=… rows=…`) across all ~260 batches. I checked only the global reconciliation and the drop counts, not each batch.
- **`lib/clean.awk`**: read; it only strips CRs, the header, and blank lines. Not implicated.
- **`lib/sum.awk`**: read; `printf "%.2f"` on a float sum. Not verified whether float accumulation adds error; the 19522.25 match suggests it does not matter here.
- **Git history**: not inspected (single commit `52eebde task t1_needle`).
- **No tests exist** in the repo, and the batch data is gone, so the fix cannot be verified against the original files.
