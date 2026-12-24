# Findings: 2026-11-30 ledger total short by 19522.25

## Summary

The ingest drops every row whose amount uses a thousands separator (e.g. `1,204.50`), because `lib/parse.awk` validates amounts with a regex that rejects commas. Nine such rows were dropped in the 2026-11-30 run; their amounts sum to exactly 19522.25, which is the gap between the bank (1482913.27) and the logged total (1463391.02). Fix belongs in `lib/parse.awk` (strip commas from the amount before validating). Not yet verified by re-running, because the batch files are gone.

## Observations

Most important first.

1. **The amount validator rejects commas.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   Only plain digits with an optional decimal part pass. Nothing removes thousands separators first. The only amount handling is the whitespace trim on `lib/parse.awk:5`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`

2. **The drops are logged as "not a number", with the comma amount shown.** `logs/ingest-2026-11-30.log`, the `amount ... is not a number` lines (line numbers in the log):
   - 166: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - 322: `... row=40 dropped: amount "2,310.00" ...`
   - 611: `... row=64 dropped: amount "1,050.75" ...`
   - 754: `... row=80 dropped: amount "3,999.99" ...`
   - 1025: `... row=92 dropped: amount "1,120.00" ...`
   - 1203: `... row=101 dropped: amount "1,486.20" ...`
   - 1463: `... row=104 dropped: amount "5,000.00" ...`
   - 1605: `... row=55 dropped: amount "1,333.33" ...`
   - 1786: `... row=78 dropped: amount "2,017.48" ...`

   These 9 amounts sum to 19522.25. Check: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25. The bank total minus the logged total is 1482913.27 − 1463391.02 = 19522.25. An exact match.

3. **The logged total matches the reported figure.** `logs/ingest-2026-11-30.log:2768`:
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`

4. **The other parse drops do not explain the gap.** A grep for `dropped: (empty|amount)` returned 15 lines: the 9 comma-amount lines above plus 6 `dropped: empty id` lines (e.g. log line 216 `row=69`, line 386 `row=67`). All 29 `bad date` drops have an empty date (`bad date ""`), none had a non-empty bad value. The empty-id and empty-date rows are not counted in the 19522.25 match. If they were real transactions, the match would be a coincidence, which is unlikely.

5. **Dedupe drops are by id only.** `lib/dedupe.awk:4-5`:
   `  id = $1`
   `  if (seen[id]++) {`
   The log has 374 `WARN  dedupe  id=... dropped: duplicate id` lines. The README (`README.md:8-10`) says these are mirror re-sends and ids are unique across batches, so this is probably correct. Not verified, since the batch files are gone.

6. **The sum script does not add anything.** `lib/sum.awk:4` is `  total += $3`. `$3` is the amount after parse, so a comma amount would also break the sum. Once parse normalises the amount, sum is fine.

7. **The log format does not match the scripts.** `bin/ingest.sh` writes only the `parse`/`dedupe` WARN lines to `$log` (stderr). It does not print the `INFO fetch`, `INFO parse batch=... accepted=...`, `DEBUG cache`, `ERROR upload archive returned HTTP 503`, `WARN mirror timeout` or `INFO sum total=` lines. `sum.awk` prints `total %.2f` and `records %d`, not `INFO sum total=... records=...`. So the log was written by some other wrapper, and its `row=` numbers are the global line number in the concatenated, cleaned stream (`NR` in `parse.awk`), not per batch.

## Hypotheses

- **H1 (main, strongly supported):** the thousands-separator comma in amounts causes the drops. The exact sum match is strong evidence.
  - Test: create a small CSV with `id;date;payee;amount` rows such as `TX-1;2026-11-30;x;1,204.50` and run `sh bin/ingest.sh <dir> <outdir>`. Before the fix, the row is dropped and logged. After the fix, `total` includes it.
  - Test on the log: confirm the 9 amounts above are the only comma amounts that were dropped (done, 9 found).
- **H2 (less likely):** the empty-id and empty-date drops (6 + 29 rows) hide real transactions with other problems. The exact match argues against this. It could be checked only with the batch files, which are gone.

## Open questions

- Are the empty-id and empty-date rows real transactions or junk lines? The batch files are gone, so this cannot be checked from here.
- Could a dropped row contain a comma amount with no matching log line? The `WARN` lines are printed for every drop, so probably not.
- Does the bank's amount include a negative sign or other format on any row? Not checked.
- The log was written by a wrapper not in this repo. Its `total` may be computed differently from `out/totals.txt`. The output file is not in the repo, so this was not checked.

## Where to look first

1. `lib/parse.awk` — line 5 (amount trim) and line 14 (validation regex). The fix probably belongs here: remove commas from `amount` before the regex test (e.g. `gsub(/,/, "", amount)`, next to the existing trim on line 5). Alternative: `lib/clean.awk`, which already handles per-line cleanup, but it works on whole lines and is the wrong place for field-level rules.
2. `logs/ingest-2026-11-30.log` — lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786 (the comma-amount drops) and 2768 (total).
3. `README.md:8-12` — states the dedupe rule and that batch files are deleted after each run, which explains why the data cannot be recovered.

## Not examined

- **Batch files:** deleted after each run (`README.md:12`), so the raw data was not available.
- **`out/totals.txt`:** not in the repo.
- **Git history:** only one commit (`6061dfa task t1_needle`), so no history of the scripts was examined.
- **Individual `dedupe` drops (374):** not checked against the batch data. Only a sample of log lines was read.
- **Other log noise** (`cache`, `gc`, `mirror`, `upload`): not related to the total, so not analysed.
- **No commands were run.** The investigation used file reads and search only. Nothing in the repo was modified.
