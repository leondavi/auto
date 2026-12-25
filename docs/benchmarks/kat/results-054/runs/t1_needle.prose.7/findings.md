# Findings: 2026-11-30 ledger total short by 19522.25

## Summary

The run's total (1463391.02) is short of the bank's (1482913.27) by exactly 19522.25. That equals the sum of the nine amounts the parser rejected because they contain thousands separators (`"1,204.50"` etc.); `lib/parse.awk` does not accept commas in amounts. Fix belongs in `lib/parse.awk`, not the dedupe or sum stages. Investigation only; no repo files changed.

## Observations

1. **Final totals in the log** (`logs/ingest-2026-11-30.log:2768-2770`):
   - `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   - `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   - 48685 read − 48266 summed = 419 dropped. This equals 45 parse WARNs + 374 dedupe WARNs, so the accounting is internally consistent.

2. **The nine comma-amount drops** (`logs/ingest-2026-11-30.log`, all `WARN  parse`):
   - 166: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - 322: `... row=40 dropped: amount "2,310.00" is not a number`
   - 611: `... row=64 dropped: amount "1,050.75" is not a number`
   - 754: `... row=80 dropped: amount "3,999.99" is not a number`
   - 1025: `... row=92 dropped: amount "1,120.00" is not a number`
   - 1203: `... row=101 dropped: amount "1,486.20" is not a number`
   - 1463: `... row=104 dropped: amount "5,000.00" is not a number`
   - 1605: `... row=55 dropped: amount "1,333.33" is not a number`
   - 1786: `... row=78 dropped: amount "2,017.48" is not a number`
   - Sum: 19522.25, exactly the bank gap. grep found 9 "not a number" lines in total.

3. **The validator rejects the comma form** (`lib/parse.awk:5`, `:14`):
   - `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`: trims whitespace only, never removes `,`.
   - `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`: rejects any comma, so `1,204.50` is dropped.
   - `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"` (line 15): the warning that records the drop.

4. **Pipeline wiring** (`bin/ingest.sh:11-15`): `cat "$src"/*.csv | clean.awk | parse.awk 2>>"$log" | dedupe.awk 2>>"$log" | sum.awk > "$out/totals.txt"`. Parse drops go only to the log. Nothing else in the pipeline sees the rejected rows, so the total is silently low.

5. **Dedupe and sum are unchanged by this bug:** `lib/dedupe.awk:5` (`if (seen[id]++) {`) drops by id alone, and `lib/sum.awk:4` (`total += $3`) adds the third field. Neither is needed to explain the 19522.25 gap.

6. **Other parse drops are not the gap:** 36 of the 45 parse WARNs are `bad date ""` or `empty id`. Those rows have no usable amount, so they are not the source of the gap. The exact match with the nine comma rows is strong evidence, but the other rows' amounts were not checked.

7. **Noise in the log:** repeated `WARN  mirror  timeout ... retrying`, `ERROR upload  archive returned HTTP 503`, and `ERROR cache  stale entry evicted`. These are retried or unrelated and do not change the sum. `upload archived` (line 2769) indicates the output was uploaded.

## Hypotheses

- **H1 (strong, supported by exact arithmetic):** The parser rejects amounts with thousands separators, and the nine rejected rows account for the entire gap. Test: add comma-stripping to parse.awk, then run on a fixture with `"1,204.50"` and confirm it is accepted and summed. Alternatively, `awk` a sample batch with the fix and check the total.
- **H2 (less likely, untested):** Some rows with a bad date or empty id might also carry comma amounts or other valid amounts that were lost. Nothing in the evidence shows this; it would only change the total if those rows are real transactions.
- **H3 (not indicated):** Dedupe dropping legitimate rows. 374 dedupe drops are logged without amounts, so they cannot be verified from the log. The arithmetic does not require them.

## Open questions

- Are the batch files truly gone? README says they are deleted after each run, so the source CSVs cannot be re-run. Any regression test must use a fixture.
- Does the bank's 1482913.27 count any of the 374 dedupe-dropped rows as separate transactions? Log lines do not show amounts, so this cannot be checked from the log.
- What format do the bank's CSVs use for amounts (thousands comma always, or only sometimes)? Affects whether the fix should strip all commas or only thousands commas.
- Should a value like `1,20.50` (bad grouping) be accepted? Not examined.

## Where to look first

1. `lib/parse.awk` lines 4-5 and 14: where amount is read, trimmed, and validated. The fix likely goes here, e.g. `gsub(/,/, "", amount)` before the regex test. Watch for `1.234,50`-style European formats, which the bank data does not appear to use.
2. `bin/ingest.sh:11-15`: confirms that parse stderr goes only to the log, which is why this was silent.
3. `README.md:7-10`: describes the cleaning/parse/dedupe contract. Update if the accepted amount format changes.

## Not examined

- `lib/clean.awk`: read in full; it only strips CR and header/blank lines, so not relevant to the gap.
- `lib/dedupe.awk` and `lib/sum.awk`: read in full; not the cause, but dedupe key choice (id only) was not validated against real data.
- Full log, lines 1-2770: sampled via grep and targeted reads. I did not read every line. Nothing I saw contradicts the findings.
- Git history: `git log` was not checked. The repo has one commit (`147eb04 task t1_needle`), so there is no history of the parser change.
- The bank statement: not provided, so 1482913.27 is taken as the reference.
