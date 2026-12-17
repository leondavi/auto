# Findings: ledger total short by 19522.25 on 2026-11-30

## Summary

The gap is fully explained by the parser rejecting amounts written with a thousands separator (e.g. `1,204.50`). Nine such rows were dropped in the 2026-11-30 run, and their amounts sum to exactly 19522.25 (1482913.27 - 1463391.02). The fix belongs in `lib/parse.awk`, where the amount validation rejects commas. Nothing was changed in the repository.

## Observations

1. **Cause: comma amounts rejected in parse stage.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This regex has no allowance for `,` thousands separators. The rejected rows are logged with the warning at `lib/parse.awk:15`, which the log captures via `bin/ingest.sh:13` (`2>>"$log"`).

2. **Nine drops in the log, all comma amounts.** `logs/ingest-2026-11-30.log` (grep for `amount ".*,`):
   - line 166: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - line 611: `WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - line 754: `WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - line 1025: `WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - line 1203: `WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - line 1463: `WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - line 1605: `WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - line 1786: `WARN  parse   row=78 dropped: amount "2,017.48" is not a number`
   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**, identical to the bank gap.

3. **Run totals.** `logs/ingest-2026-11-30.log:2768`:
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   `logs/ingest-2026-11-30.log:2770`: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   48685 read - 48266 accepted = 419 dropped (the 9 comma rows are among them).

4. **Pipeline order.** `bin/ingest.sh:11-15`: `cat` -> `clean.awk` -> `parse.awk` (2>> log) -> `dedupe.awk` (2>> log) -> `sum.awk` > `out/totals.txt`. Because parse runs before dedupe and sum, the rejected rows never reach `seen[]` or the total, so the drop is purely in parse.

5. **Other drops present but not in the gap.** `parse.awk:3-4` and `dedupe.awk` produce other drops: `bad date ""` (e.g. log line 15, 146, 157), `empty id` (line 216), and ~374 `duplicate id` drops (dedupe, e.g. line 16 `id=TX-101286`). The gap equals the comma sum exactly, so these other drops are presumably matched by the bank's figure or are not counted by it. This is inferred from the exact match, not checked against the bank.

6. **Noise in the log, not related to the total.** `ERROR cache stale entry evicted` (e.g. line 19), `WARN mirror timeout ... contacting mirror-2` (line 2762), and `ERROR upload archive returned HTTP 503` (line 70) appear. The total is computed from the batch files as read, and the exact match to the bank gap suggests these did not affect the sum.

## Hypotheses

- **H1 (strong, supported by arithmetic):** Rows whose amount contains a thousands comma are rejected by `lib/parse.awk:14` and silently lost from the total. Test: after the fix, re-run on a batch containing `1,204.50`-style rows and confirm the row is accepted and summed as 1204.50. Or check that the fixed parser on the logged rows produces 1482913.27 (requires batch files, which are gone; the log shows only the reject lines, not the full rows).
- **H2 (less likely):** `dedupe.awk` drops legitimate distinct transactions because it keys only on `$1` (id). The README says ids are unique across batches, so this is probably intended; the exact match to the gap argues against it being the cause of this shortfall.

## Open questions

- Full batch rows for the nine comma-amount transactions are not in the log (only `row=` number and amount). Whether the amounts have a sign, currency, or other formatting is unknown.
- Whether the bank's 1482913.27 excludes the `bad date` / `empty id` / `duplicate id` rows is inferred from the exact match, not verified.
- Whether `clean.awk` or the source CSVs ever quote amounts (e.g. `"1,204.50"`). The log shows the amount without quotes, so it likely arrived unquoted, which means the `;` delimited field stays intact.

## Where to look first

1. `lib/parse.awk` line 4-5 and line 14: where amount is taken (`amount = $4`), trimmed (`gsub(/^[ \t]+|[ \t]+$/, "", amount)`), and validated. A comma-stripping step (e.g. `gsub(/,/, "", amount)`) before the regex check is the likely fix location. This is the cause, not a symptom.
2. `bin/ingest.sh` lines 11-15: confirms the pipeline order, so the fix need not change the shell script.
3. `README.md` lines 7-10: documents the format (`id;date;payee;amount`, semicolon-separated). It does not mention thousands separators, so the README may also need an update.

## Not examined

- `.git` history: only one commit (`ad7646c task t1_needle`), so there is no earlier version of `parse.awk` to compare.
- The middle of the log (about 2,700 lines of per-batch chunk, cache, and GC DEBUG output) beyond the WARN/ERROR/INFO lines. Those are noise relative to the total.
- Batch CSV files: they are deleted after each run per `README.md:12`, so they cannot be inspected.
- `lib/clean.awk`: read, but it only strips CRs, headers, and blank lines; no amount handling.
- Test suite: none exists in the repository (only `bin/`, `lib/`, `README.md`, `logs/`).
