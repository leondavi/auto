# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary

The run dropped nine rows whose amounts contain a thousands separator (for example `"1,204.50"`). `lib/parse.awk` rejects these because its amount regex allows no comma. The nine rejected amounts sum to exactly 19522.25, which is the gap between the bank figure (1482913.27) and `out/totals.txt` (1463391.02). The fix belongs in `lib/parse.awk`, not in the pipeline or the summing step.

## Observations

1. **Root cause, the amount check rejects commas** — `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The regex accepts only plain digits with an optional decimal point. Any amount with a `,` thousands separator fails it, and the row is dropped with a WARN (`lib/parse.awk:15`, `print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`). Nothing normalises the commas first. The only normalisation is whitespace trimming, `lib/parse.awk:5`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`

2. **The log shows exactly nine such drops.** A search for `is not a number` returned all matches (no pagination notice). Each line is in `logs/ingest-2026-11-30.log`:
   - line 166: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`  → 1204.50
   - line 322: `WARN  parse   row=40 dropped: amount "2,310.00" is not a number`  → 2310.00
   - line 611: `WARN  parse   row=64 dropped: amount "1,050.75" is not a number`  → 1050.75
   - line 754: `WARN  parse   row=80 dropped: amount "3,999.99" is not a number`  → 3999.99
   - line 1025: `WARN  parse   row=92 dropped: amount "1,120.00" is not a number`  → 1120.00
   - line 1203: `WARN  parse   row=101 dropped: amount "1,486.20" is not a number`  → 1486.20
   - line 1463: `WARN  parse   row=104 dropped: amount "5,000.00" is not a number`  → 5000.00
   - line 1605: `WARN  parse   row=55 dropped: amount "1,333.33" is not a number`  → 1333.33
   - line 1786: `WARN  parse   row=78 dropped: amount "2,017.48" is not a number`  → 2017.48

   Sum: 19522.25. Bank minus ours: 1482913.27 − 1463391.02 = 19522.25. The match is exact.

3. **The pipeline sends rejected rows to the log, not to the output.** `bin/ingest.sh:13` runs `parse.awk` with `2>>"$log"`, so the WARN lines land in the log while the valid rows continue to `dedupe.awk` and then `sum.awk`. Nothing reports the total number of dropped rows or the sum of the dropped amounts, so the loss was silent in the output file.

4. **Summing step is simple and not the cause.** `lib/sum.awk:4` is `  total += $3`. It adds whatever amount parse passed, with no filtering. `lib/sum.awk:4` trusts parse's validation entirely.

5. **Dedupe drops many rows, but the log gives only ids.** `lib/dedupe.awk:5` is `  if (seen[id]++) {`, and `lib/dedupe.awk:6` logs `WARN  dedupe  id=... dropped: duplicate id` with no amount. Hundreds of these appear in the log. The README (line 9) says duplicates are the bank's mirror re-sends. Because the log has no amounts for these rows, their effect on the total cannot be measured from the log. The exact match in item 2 makes it unlikely that dedupe explains the gap, but it is not ruled out (see Open questions).

6. **Other drop reasons (not the cause, probably).** The log also has `WARN  parse ... dropped: bad date ""` (e.g. line 15, `row=107`), `dropped: empty id` (e.g. line 216, `row=69`), and some `ERROR` lines about cache eviction and upload 503 retries (for example line 1816, `ERROR upload  archive returned HTTP 503, will retry in 30s`). The amounts for the bad-date and empty-id rows are not logged. The total match suggests they do not affect the gap, but the log cannot prove it.

7. **No summary line found in the log.** Searches for `^total`, `^records`, and `done` found nothing. I did not read the log to its end (I sampled through about line 2330, batch 0219), so a total line could exist further down that I did not see. The total in `out/totals.txt` is taken from the task statement (1463391.02), not from the log.

## Hypotheses

- **H1 (strong, supported by the exact sum):** Comma-thousands amounts are rejected by `lib/parse.awk:14`, and their total explains the whole 19522.25 gap.
  *Test:* patch the amount in `parse.awk` to strip commas (for example, `gsub(/,/, "", amount)` before line 14), then re-run on any batch that contains these amounts. The nine amounts above should be accepted. Note that the batch files are gone, so the check must use a recreated sample. The log lines (for example `row=72`, `row=40`) give the row numbers and amounts to rebuild a fixture.

- **H2 (weak):** Dedupe removes legitimate rows that share an id with a different transaction. The README says ids are unique across batches, so this would contradict the README.
  *Test:* the batch files are gone, so this cannot be tested on the 2026-11-30 data. Future runs could log the amount of each deduped row to check.

## Open questions

- Do the bad-date and empty-id drops (for example `row=107`, `row=69`) represent real transactions that are wrongly rejected? Their amounts are not logged, so I could not check. A total match with only the nine comma rows suggests they are real rejections, but I have not verified this.
- Is the comma a thousands separator in every case, or could a comma ever be a decimal separator in some batch? The nine rows all use `X,XXX.XX` form, which suggests thousands. The fix should handle only thousands separators and should not change the decimal point.
- Do any amounts exist with a leading `+` or a currency symbol? The log does not show any such rejections (only the nine comma cases), so these are not known to occur.

## Where to look first

1. `lib/parse.awk:14` (the amount regex) and `lib/parse.awk:5` (where amount is normalised). The fix belongs here, to strip thousands separators before the regex check.
2. `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786 (the nine dropped amounts). Use these to build a regression fixture.
3. `bin/ingest.sh:13` (the parse step and its log redirect). Context for how the drops reach the log but not the output.
4. `README.md:9–10` and `README.md:12`. The README says batch files are deleted after each run, so there is no way to re-run 2026-11-30 from the original data.

## Not examined

- **Full log:** the log is about 2,400+ lines, and I searched it rather than reading all of it. I read the WARN, ERROR, and INFO summary lines and sampled around them. Any drop reason that does not match `WARN  parse|WARN  dedupe` was not searched exhaustively.
- **Git history:** the repository has a single commit (`96b8157 task t1_needle`), so there is no history to explain when the regex was introduced.
- **Batch files:** they are deleted by design (README line 12), so the input could not be inspected. Conclusions rest on the log.
- **Not run:** I did not run `bin/ingest.sh` or any other script. The fix has not been tested. Shell commands were restricted in this run, so I used file reads and searches only.
