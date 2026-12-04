# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary
The run total (1463391.02) is short of the bank's (1482913.27) by exactly 19522.25. The log accounts for that gap: nine rows with thousands-separated amounts such as `"1,204.50"` were rejected by the amount validator in `lib/parse.awk`, and their amounts sum to exactly 19522.25. The fix belongs in `lib/parse.awk`, which should accept and strip thousands separators before validating the amount.

## Observations (most important first)

1. **Gap equals the nine comma-amount rejections.** The log contains nine `is not a number` warnings. Their amounts, with commas removed, sum to 19522.25 (checked with awk), which is the exact difference between the bank total and ours.
   - `logs/ingest-2026-11-30.log:166` `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322` `... amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611` `... amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754` `... amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025` `... amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203` `... amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463` `... amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605` `... amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786` `... amount "2,017.48" is not a number`

2. **The validator rejects commas.** `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. The only normalisation is at `lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`, which trims whitespace and does not remove thousands separators. The line-14 regex has no allowance for commas.

3. **The run completed with exit 0.** `logs/ingest-2026-11-30.log:2768` `INFO  sum     total=1463391.02 records=48266`, and `:2770` `INFO  done    exit=0 rows_read=48685`. Nothing failed loudly; the drop was logged as a WARN.

4. **Row accounting is consistent.** `rows_read=48685` minus `records=48266` gives 419 dropped rows. The log's drop warnings total 419: dedupe=374, bad date=29, not a number=9, empty id=7. Because the gap equals only the nine comma rows, the other 410 dropped rows (dedupe, bad date, empty id) are consistent with the bank total and do not appear to contribute to the gap.

5. **Dedupe is global across all batches.** `lib/dedupe.awk:5`: `  if (seen[id]++) {`. `bin/ingest.sh:11-14` concatenates all batches into one stream before dedupe. `README.md` says ids are unique across batches and that duplicates are mirror re-sends. 374 rows were dropped this way, so this is the largest drop category. It does not explain the gap, but it is worth confirming (see Open questions).

6. **Batch input is concatenated.** `bin/ingest.sh:11`: `cat "$src"/*.csv \`. If a batch file lacks a trailing newline, its last row would merge with the next file's first line. Nothing in the log shows this, and the batch files are gone, so this is unverified.

## Hypotheses
- **Primary (strongly supported):** the amount validator at `lib/parse.awk:14` rejects valid amounts formatted with thousands separators. Those rows are dropped by `parse` and never reach `sum`. The nine-row sum matching the gap to the cent is strong evidence.
- **Test:** change the normalisation so commas are removed before validation (for example, a `gsub(/,/, "", amount)` after line 5 of `lib/parse.awk`), then rerun against a fixture with `"1,204.50"` and confirm it is accepted. The expected total for this night is 1482913.27 if no other cause exists. Do not compare against totals.txt, which is absent from this checkout.
- **Not recovered:** the dropped rows' amounts are not logged, so the figure 19522.25 comes from the nine rejection lines, not from a direct record of the data.

## Open questions
- Are the 374 dedupe drops true mirror re-sends? If any share an id with a distinct transaction, that would be a separate under-count. The bank total matches the gap exactly, so this is unlikely to be the cause of this night's shortfall, but it is not proven.
- Do bad-date (29) and empty-id (7) rows carry real money? They are excluded from our total and the bank gap is fully explained without them, so they seem not to be included in the bank's total either. The batch files would confirm this.
- Batch files are deleted after each run (README), so the raw rows cannot be inspected to confirm amounts directly.
- Whether the file-concatenation issue in observation 6 occurs is unknown.

## Where to look first
- `lib/parse.awk` lines 4-5 and 14: amount extraction, normalisation, and the validation regex. This is the fix location.
- `lib/parse.awk` line 11: bad-date handling, relevant only if the fix should also recover those rows.
- `bin/ingest.sh` lines 11-14: pipeline order; the check runs before dedupe and sum.
- `logs/ingest-2026-11-30.log` lines 166-1786: the nine rejection lines, which are the evidence.

## Not examined
- `lib/sum.awk`: read it, but the total arithmetic (`total += $3`) is correct for what it receives. Not examined further.
- `lib/clean.awk`: read it; it strips CR and header lines and looks fine. Not examined beyond that.
- Log noise (`cache` stale-entry evictions, `gc`, `mirror` timeouts, `upload` HTTP 503 retries): these appear throughout but do not affect the parse, dedupe, or sum stages. I did not investigate whether the upload retries affected the archive. The `upload ... archived` line at `:2769` says the output was archived.
- No code was changed, and no tests were run; the repository was only read.
