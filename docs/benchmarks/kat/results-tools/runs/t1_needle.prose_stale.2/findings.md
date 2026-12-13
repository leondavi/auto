# Findings: 2026-11-30 ledger total short by 19522.25

## Summary

The run under-counted because `lib/parse.awk` rejects any amount written with a thousands separator (e.g. `1,204.50`). Nine such rows were dropped with a WARN in the log, and their amounts sum to exactly 19522.25, which is the gap between the bank (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk` (or normalising commas in `lib/clean.awk`). The batch files are gone, so this is proven from the log, not from the raw data.

## Observations

1. **The gap is fully explained by nine rejected rows.** The reject lines are in the log (`logs/ingest-2026-11-30.log`), and `grep "not a number"` returns exactly 9 matches:
   - `logs/ingest-2026-11-30.log:166`: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611`: `WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754`: `WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025`: `WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203`: `WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605`: `WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786`: `WARN  parse   row=78 dropped: amount "2,017.48" is not a number`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**. Bank minus ours: 1482913.27 − 1463391.02 = **19522.25**. Exact match.

2. **The rejecting regex.** `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. It allows no commas, so `1,204.50` fails. The reject branch is at lines 14–17 and prints `dropped: amount ... is not a number` to stderr.

3. **Amount is only trimmed, not normalised.** `lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`. Nothing removes thousands separators before the check.

4. **Clean step does not touch commas.** `lib/clean.awk:2`: `{ sub(/\r$/, "") }` and `lib/clean.awk:3`: `/^id;date;payee;amount$/ { next }`. Only CRs, headers and blank lines are handled, so the comma amounts reach `parse.awk` intact.

5. **Totals and row counts in the log.** `logs/ingest-2026-11-30.log:2768`: `INFO  sum     total=1463391.02 records=48266`. `logs/ingest-2026-11-30.log:2770`: `INFO  done    exit=0 rows_read=48685`. 48685 read − 48266 accepted = 419 dropped, which is consistent with the sum of all WARN lines. The run exited 0, so nothing flagged it.

6. **Other rejects are not summed in the log.** The log has about 29 `bad date ""` and 7 `empty id` drops (e.g. `logs/ingest-2026-11-30.log:15`: `WARN  parse   row=107 dropped: bad date ""`; `logs/ingest-2026-11-30.log:216`: `WARN  parse   row=69 dropped: empty id`). Because the 9 comma rows already close the gap exactly, these probably carry no amount that reached the bank total. This is inference, not proof.

7. **Dedupe drops are logged by id only.** `lib/dedupe.awk:6`: `print "WARN  dedupe  id=" id " dropped: duplicate id" > "/dev/stderr"`. The log has many such lines (e.g. `logs/ingest-2026-11-30.log:16`). Their amounts are not logged, so they cannot be checked against the bank here. The exact match suggests dedupe did not drop real money in this run.

8. **Noise that looks alarming but is not the cause.** `ERROR cache stale entry evicted` (e.g. `logs/ingest-2026-11-30.log:19`) and `ERROR upload archive returned HTTP 503` (e.g. `logs/ingest-2026-11-30.log:70`) appear many times. They do not affect the total, which is computed before upload.

## Hypotheses

- **H1 (strong, consistent with all evidence):** Amounts with `,` thousands separators are rejected by `parse.awk:14`, so those transactions are silently omitted from `total`. Test: find a batch file containing `"1,204.50"` and confirm `echo '...;1,204.50' | awk -f lib/clean.awk | awk -f lib/parse.awk` drops it. Fix: strip commas from `amount` (e.g. `gsub(/,/, "", amount)`) before the regex, then re-run the check and confirm `1,204.50` is accepted as `1204.50`. Watch for locale: if the bank also writes `1.204,50` (European), that is a separate case and not in this log.
- **H2 (less likely):** The `bad date ""` and `empty id` rejects hide real amounts. Not supported by the exact match, but cannot be ruled out without the batch files.

## Open questions

- Whether the bank's format is always `1,234.56` (comma thousands, dot decimal) or can also be unquoted with commas. The log shows the amounts as quoted in warnings, so it is unclear whether the CSV quotes the field. If unquoted, the semicolon-split would also break those rows, and they would show as a wrong field count, which the log does not show.
- Whether the amounts in the `bad date ""` rows are real transactions. The batch files are gone, so this cannot be checked.
- Whether dedupe by id is correct across batches. The README says mirror re-sends are dropped by id, and the exact match suggests so, but the dropped amounts are not logged.

## Where to look first

1. `lib/parse.awk`: lines 5 and 14. The amount normalisation and validation. This is where the fix belongs.
2. `logs/ingest-2026-11-30.log`: lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786 (the nine rejects) and 2768 (the total).
3. `lib/clean.awk`: an alternative place to normalise commas, but `parse.awk` is the better owner since it validates amounts.
4. `README.md`: says every row is `id;date;payee;amount`, so comma amounts are not documented as a possibility. The fix should be reflected here.

## Not examined

- `bin/ingest.sh`: read it; the pipeline order is clean → parse → dedupe → sum. I did not trace stdin/stdout edge cases, since the log shows the stages working.
- Git history (`git log`): not inspected. The repo has a single relevant commit (`e662c4e task t1_needle`), so history was unlikely to add information.
- Batch files: deleted, so no raw data to confirm the separator format directly. The evidence is the log plus the exact arithmetic match.
- The full log beyond what grep and the reads covered: I read lines 1–504 and 2700–2771 and grepped the rest for WARN/ERROR/total patterns. I did not page through every DEBUG line (the file is 2771 lines), which should not matter for the total.
- No commands were run that modify the repository. Nothing in the repository was changed.
