# Findings: 2026-11-30 ledger total is low by 19522.25

## Summary

The run's total (1463391.02) is short of the bank's (1482913.27) by exactly 19522.25. The nine rows the run rejected for amounts written with thousands separators (for example `1,204.50`) sum to exactly 19522.25 once the commas are removed. The cause is that `lib/parse.awk` validates the amount against a plain-number regex, which rejects comma-grouped amounts. The fix belongs in `lib/parse.awk`, not in `sum.awk` or `dedupe.awk`. I did not change any repo file.

## Observations

1. **The validation regex rejects comma-grouped amounts.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   Only the whitespace trim happens before it, at `lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`. Nothing removes `,`, so `1,204.50` fails and the row is dropped with a WARN.

2. **The rejected-row warnings in the log account for the gap exactly.** The log has 9 lines of the form `WARN  parse   row=N dropped: amount "X" is not a number`. Their amounts are:
   `1,204.50`, `2,310.00`, `1,050.75`, `3,999.99`, `1,120.00`, `5,000.00`, `1,333.33`, `2,017.48`, `1,486.20`.
   With commas stripped they sum to 19522.25. That equals `1482913.27 - 1463391.02` (19522.25) to the cent. Those 9 log lines are the only "not a number" rejections in the log.

3. **Row accounting is internally consistent.** The final line is `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`, and the sum line is `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`. Drops by reason: 374 duplicate id, 29 bad date, 9 not a number, 7 empty id. That totals 419, and 48266 + 419 = 48685. So no rows vanished silently; every non-accepted row has a WARN line.

4. **The total is produced by `lib/sum.awk`, which only sums what reaches it.** `lib/sum.awk:4`: `  total += $3`. `bin/ingest.sh:11-15` pipes `clean.awk | parse.awk | dedupe.awk | sum.awk > $out/totals.txt`. Stderr from parse and dedupe goes to `$INGEST_LOG` (default `/dev/stderr`), which is consistent with the WARN lines in the log.

5. **Dedupe is an unlikely cause.** `lib/dedupe.awk:5`: `  if (seen[id]++) {`. It drops 374 rows as duplicate ids. The README (`README.md:8-10`) says the bank re-sends rows and ids are unique across batches, so dropping them is intended. The gap matches the comma rejections exactly, which argues against dedupe dropping real rows. This is inference, not proof: the bank's figure might also dedupe, and I cannot check that without the batch files.

6. **Other log noise, probably unrelated to the total.** The log is full of `WARN mirror timeout`, `ERROR upload archive returned HTTP 503`, and `ERROR cache stale entry evicted`. The run still ends with `upload  out/totals.txt archived` and exit 0. I see no evidence these change the sum.

7. **Commas in the data are probably the only reason 'not a number' rows appear.** The README (`README.md:7`) says the input is semicolon-separated, and the amounts in the log are shown with commas but no quoting. Thousands separators are the simplest explanation for the rejected values. I did not confirm this against the batch CSVs, which are deleted.

## Hypotheses

- **H1 (strong, mostly confirmed by arithmetic):** Amounts formatted with thousands separators are rejected by `lib/parse.awk:14`, so their value is never summed. The rejected values total 19522.25, which equals the bank/run gap.
  - Test: feed a small file with `1,204.50;` through `clean.awk | parse.awk` and confirm it is dropped. I attempted this but the shell tool refused the piped `awk -f` form, so it is untested. Run the existing repo code on a synthetic batch in a temp directory with `sh bin/ingest.sh <tmpdir> <tmpout>` to confirm.
  - Fix direction: in `lib/parse.awk`, strip thousands separators before validating, e.g. `gsub(/,/, "", amount)` after line 5, keeping the regex at line 14 strict. Confirm that the regex still rejects genuinely malformed values. Also consider whether `1.234,50` (European style) can appear; the log shows only the `1,234.56` form.
- **H2 (weak):** Some rows dropped for `bad date ""` (29) or `empty id` (7) also carry real amounts the bank counts. The exact match with H1 makes this unlikely, because it would need those amounts to net to zero. The log does not record their amounts, so this cannot be excluded from the log alone.

## Open questions

- Were the 19522.25 of rejected amounts really the only missing money? The match is exact, but the bad-date and empty-id rows have no logged amounts. The bank statement would settle this with a per-row comparison, which needs the batch files that are gone.
- Does the bank treat the 374 duplicate-id rows as duplicates? The README says yes. If the bank counts them, the gap would be larger than 19522.25, so the exact match suggests it does not.
- Is the log written by `bin/ingest.sh` or by a wrapper? `bin/ingest.sh` only sends awk stderr to the log. The `fetch`, `cache`, `gc`, `sum`, and `upload` lines are not generated by any code in this repo. The `sum total=` line also differs from `lib/sum.awk`'s `total %.2f` format. So the log came from a different (possibly newer or wrapper) runner, and the code in this repo may not be exactly what produced the run. Worth confirming before relying on the code paths.

## Where to look first

1. `lib/parse.awk:5` and `lib/parse.awk:14`. The amount normalisation and the validation regex. This is the fix location.
2. `logs/ingest-2026-11-30.log`, lines with `not a number` (9 lines, around lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786). They are the evidence for the 19522.25 figure.
3. `bin/ingest.sh:11-15`. The pipeline and how parse/dedupe stderr is routed to the log.
4. `README.md:7-12`. The format contract (semicolon-separated, unique ids) that the fix must preserve.

## Not examined

- **The batch CSVs.** They were deleted per `README.md:12`, so I could not look at raw amounts, dates, or ids. Everything about the input comes from the log.
- **Other lib files in depth.** I read `clean.awk`, `dedupe.awk`, and `sum.awk` in full. They are short and do not touch amounts beyond `sum.awk`'s `total += $3`.
- **Running the pipeline.** I tried a small reproduction with `awk -f lib/clean.awk | awk -f lib/parse.awk`, and the shell refused the command, so H1 is confirmed only by arithmetic on the logged values. There is no `repro.sh`.
- **Git history.** The repo has one commit (`a1c18cd task t1_needle`), so there is no history to compare.
- **Locale-related parsing in `sum.awk`'s `printf`.** Not relevant to the gap, which is a missing-rows problem, not a formatting one.
