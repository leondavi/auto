# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary

The run total is 1463391.02 and the bank says 1482913.27, a gap of 19522.25. The gap is fully explained by nine rows that `lib/parse.awk` rejected because their amounts contain a thousands separator (for example `1,204.50`). The nine amounts sum to exactly 19522.25 (1463391.02 + 19522.25 = 1482913.27). The fix belongs in `lib/parse.awk`, which should accept comma-grouped amounts. Nothing in the repo was changed.

## Observations

1. **The amount validator rejects commas.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This regex allows only digits and an optional `.decimal`. `lib/parse.awk:5` strips only leading and trailing spaces/tabs, so `1,204.50` is never normalised:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`

2. **The log records nine rejections for comma amounts.** Each is a `WARN parse` line from `lib/parse.awk:15` in the `dropped: amount ... is not a number` format:
   - `logs/ingest-2026-11-30.log:166` `row=72 amount "1,204.50"`
   - `logs/ingest-2026-11-30.log:322` `row=40 amount "2,310.00"`
   - `logs/ingest-2026-11-30.log:611` `row=64 amount "1,050.75"`
   - `logs/ingest-2026-11-30.log:754` `row=80 amount "3,999.99"`
   - `logs/ingest-2026-11-30.log:1025` `row=92 amount "1,120.00"`
   - `logs/ingest-2026-11-30.log:1203` `row=101 amount "1,486.20"`
   - `logs/ingest-2026-11-30.log:1463` `row=104 amount "5,000.00"`
   - `logs/ingest-2026-11-30.log:1605` `row=55 amount "1,333.33"`
   - `logs/ingest-2026-11-30.log:1786` `row=78 amount "2,017.48"`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25, which matches the gap exactly.

3. **The run reports success despite the drops.** The summary is `logs/ingest-2026-11-30.log:2768`:
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   and `logs/ingest-2026-11-30.log:2770`:
   `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   The run exits 0 with no error, so the short total went out silently. `bin/ingest.sh:13` sends parse warnings to the log, not to a failure path:
   `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`

4. **Other parse drops exist but were not added to the gap.** The log has 36 `WARN parse` lines matching `empty|bad date`. The first is `logs/ingest-2026-11-30.log:15`: `row=107 dropped: bad date ""`. The 9 comma rows account for the whole gap to the cent, so these 27 rows (about 36 minus the 9 comma rows) look like they did not change the total. This is not verified, because the batch files are gone.

5. **Dedupe drops are by id only.** `lib/dedupe.awk:4-5`:
   `  id = $1`
   `  if (seen[id]++) {`
   Many `WARN dedupe ... duplicate id` lines appear (for example `logs/ingest-2026-11-30.log:16`). The dedupe log line does not include the amount, so the amounts of dropped duplicates cannot be checked from the log. Since the gap is already fully explained, these duplicates do not appear to be the cause.

6. **Batch structure.** Batches are `batch=0001` to `batch=0018` or more, each with `fetch`, `parse rows=` and `parse accepted= dropped=` lines (for example `logs/ingest-2026-11-30.log:5-7`). `rows_read=48685` (line 2770) minus `records=48266` (line 2768) is 419, which equals the total of parse and dedupe drops. This was not checked line by line.

## Hypotheses

- **Primary (strong):** comma-grouped amounts (`1,204.50`) are rejected by `lib/parse.awk:14`, and this caused the 19522.25 shortfall. Test: add `gsub(/,/, "", amount)` in `lib/parse.awk` before line 14 (or in `lib/clean.awk`), then re-run on a fixture containing `1,204.50;...` and confirm the amount is kept (`1204.50`). The sum over the nine logged values should equal 19522.25.
- **Secondary (not needed for this gap):** `dedupe.awk` keys only on id. If the bank ever re-sends the same id with different content, real amounts would be dropped without a warning. Test: check whether duplicate ids in future batches have identical amount and date.
- **Process:** a non-zero exit or a reconciliation check against the bank total would have caught this. This is a design improvement, not the root cause.

## Open questions

- The batch files are deleted, so the 27 empty-date rows and the dropped duplicates cannot be re-checked against the bank. The exact cent match suggests they are not part of the gap, but this is inference.
- Whether comma amounts appear only in certain batches or sources (the log shows them spread across batches 0002 to 0017 at least). The source format (`id;date;payee;amount`) is not documented beyond the README, which does not mention thousands separators.
- The `row=` numbers in the parse warnings count lines after `clean.awk`, across the concatenated stream (`bin/ingest.sh:11-13`), not per batch. They are useful for finding the line but not the batch file.

## Where to look first

1. `lib/parse.awk:5` and `lib/parse.awk:14`: the amount normalisation and validation. This is where the fix belongs.
2. `logs/ingest-2026-11-30.log:166-1786`: the nine comma-amount rejections.
3. `logs/ingest-2026-11-30.log:2768-2770`: the reported total and the silent exit=0.
4. `bin/ingest.sh:13`: parse warnings go to the log and do not fail the run.
5. `README.md:7-10`: documents the input format (`id;date;payee;amount`) and does not mention separators.

## Not examined

- The full 197 KB log, line by line. I used targeted searches for WARN, INFO parse, and summary lines. I did not read the DEBUG fetch, cache, or gc lines in detail, because they did not seem to bear on the amounts.
- The git history beyond the single commit `abd5b6d task t1_needle`. I did not diff the scripts against earlier versions to see whether the comma regex changed.
- Batch-file contents (deleted). The amounts for the 9 rows are taken from the WARN lines.
- I did not run the scripts. No test was run, so the fix has not been verified by execution.
