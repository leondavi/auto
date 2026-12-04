# Findings

**Summary:** The shortfall (1482913.27 − 1463391.02 = 19522.25) is exactly the sum of the 9 rows that `lib/parse.awk` rejected as "not a number" because the amount has a thousands separator (e.g. `1,204.50`). The cause is the strict amount regex in `lib/parse.awk`; the fix belongs there.

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` accepts only plain digits with an optional decimal part. Amounts like `1,204.50` fail and the row is dropped (`lib/parse.awk:15` logs `... dropped: amount "..." is not a number`, then `next`). The row never reaches `sum.awk`.
2. The log has exactly 9 such warnings (logs/ingest-2026-11-30.log lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786), e.g. line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`. Amounts: 1,204.50; 2,310.00; 1,050.75; 3,999.99; 1,120.00; 1,486.20; 5,000.00; 1,333.33; 2,017.48.
3. I summed those amounts (commas removed) with awk: **19522.25**, which equals the reported gap to the cent. Nothing else needs to explain the difference.
4. Final log lines: `logs/ingest-2026-11-30.log:2768` `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`, and `:2770` `... INFO  done    exit=0 rows_read=48685`. The run exited 0 despite the drops, so nothing flagged the loss.
5. Other drops in the log (counted with awk): 29 `bad date ""`, 7 `empty id`, 374 `duplicate id`. They are not needed to explain the gap. Rows with empty date/id are plausibly malformed, but see Open questions.
6. `bin/ingest.sh:11-16` pipeline: `clean.awk | parse.awk 2>>$log | dedupe.awk 2>>$log | sum.awk`. Warnings go to the log only; there is no drop-count check or non-zero exit.
7. `lib/sum.awk` just does `total += $3`, so any parsed amount works. If commas are not stripped before this, awk reads `1,204.50` as `1` (wrong), so the comma must be removed in parse.awk before `print id, date, amount` (`lib/parse.awk:18`).
8. Input is `;`-separated (`README.md`), so a comma inside the amount is unambiguous as a thousands separator, not a field delimiter.

## Hypotheses
- Cause (strongly supported, numerically exact): the bank files contain some amounts formatted with a thousands comma, and parse.awk drops them. Test: build a small CSV with `TX-1;2026-11-30;x;1,204.50` plus normal rows, run `sh bin/ingest.sh <dir> <outdir>`, and confirm the row is dropped and the total omits it. After the fix it should be counted as 1204.50.
- Suggested fix: in `lib/parse.awk`, after the trim at line 5, strip thousands separators, e.g. `gsub(/,/, "", amount)`, ideally only when the value matches `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$` so garbage still gets rejected. Keep the plain-number check at line 14 afterwards.

## Open questions
- Are there other formats that dropped rows in the real files (e.g. European `1.204,50`, currency symbols, parentheses negatives)? The log shows only the comma form, so the exact match of 19522.25 suggests no.
- Whether the 29 bad-date and 7 empty-id drops are legitimate rejects (they happened to be zero-impact on the reconciliation gap, so the bank total apparently excludes them or they were not counted). Not verifiable without the batch files.
- Whether the 374 duplicate drops were all true mirror re-sends; the gap is fully explained without them, so presumably yes.
- Hardening (optional, a design call): make ingest exit non-zero or warn loudly when rows are dropped for "not a number", and write drop totals into out/totals.txt.

## Where to look first
- `lib/parse.awk` (lines 4-5 and 14-18): the amount handling; this is where the fix goes.
- `bin/ingest.sh`: only if adding drop-count reporting/exit status.

## Not examined
- `lib/clean.awk`, `lib/dedupe.awk`: read, no defect seen relevant to the gap.
- Per-batch chunk/cache/gc/mirror/upload log noise (503s, timeouts, stale-cache evictions): looked only for relevance; none relate to the totals, and batch accept/drop counts are consistent with the warnings I checked.
- Real batch data: deleted, so I could not run the pipeline on it. No files in the repo were modified and I did not run the pipeline.
