# Findings: ledger total short by 19522.25 on 2026-11-30

## Summary
The run undercounted because `lib/parse.awk` rejects amounts written with a thousands separator (for example `1,204.50`) and drops those rows. The nine rejected rows in the log sum to exactly 19522.25, which equals the gap between the bank (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`, not in the batch files or the dedupe/sum stages.

## Observations

1. **The gap equals the dropped comma amounts (strongest evidence).** The log has exactly 9 `is not a number` drops, and their amounts add up to the discrepancy:
   - 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**
   - 1482913.27 − 1463391.02 = **19522.25**
   - Log lines (quoted exactly):
     - `logs/ingest-2026-11-30.log:166: 2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
     - `logs/ingest-2026-11-30.log:322: 2026-11-30T02:08:42Z WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
     - `logs/ingest-2026-11-30.log:611: 2026-11-30T02:15:51Z WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
     - `logs/ingest-2026-11-30.log:754: 2026-11-30T02:19:17Z WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
     - `logs/ingest-2026-11-30.log:1025: 2026-11-30T02:26:30Z WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
     - `logs/ingest-2026-11-30.log:1203: 2026-11-30T02:31:12Z WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
     - `logs/ingest-2026-11-30.log:1463: 2026-11-30T02:37:45Z WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
     - `logs/ingest-2026-11-30.log:1605: 2026-11-30T02:41:30Z WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
     - `logs/ingest-2026-11-30.log:1786: 2026-11-30T02:46:45Z WARN  parse   row=78 dropped: amount "2,017.48" is not a number`

2. **The offending check is in `lib/parse.awk`.** The amount is trimmed but never has its commas removed, and the regex then rejects any comma:
   - `lib/parse.awk:5: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`` (trims whitespace only)
   - `lib/parse.awk:14: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`` (no thousands separator allowed)
   - `lib/parse.awk:15`: the drop message, which goes to stderr and so lands in the log.

3. **Final counts reconcile.** The totals line and the row accounting both check out:
   - `logs/ingest-2026-11-30.log:2768: 2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   - `logs/ingest-2026-11-30.log:2770: 2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   - 48685 − 48266 = 419 dropped. Those are 374 `dropped: duplicate id` (dedupe), 36 `bad date` / `empty id` (parse), and 9 `is not a number` (parse). 374 + 36 + 9 = 419.
   - Per-batch `accepted=… dropped=…` lines (for example `logs/ingest-2026-11-30.log:2766: … accepted=161 dropped=0`) also reconcile with these counts.

4. **Dedupe appears to behave as intended.** There are 374 duplicate-id drops. The bank total matches exactly once the comma rows are added back and the other drops are left out, so the dedupe drops are consistent with the bank figure. This is inferred from the arithmetic, not from bank line detail.

5. **Log noise that is probably unrelated.** The log is full of `ERROR cache stale entry evicted`, `ERROR upload archive returned HTTP 503`, `WARN mirror timeout ... retrying`, and `DEBUG gc` lines. Every batch still reports `accepted=` and `progress 260/260`, and the run exits 0. None of these explain a 19522.25 gap by themselves.

## Hypotheses
- **H1 (strong, consistent with all data):** Thousands separators in amounts (`1,204.50`) are rejected by `parse.awk` and silently dropped (with only a WARN). Fix: strip commas from `amount` before validating, for example by adding `gsub(/,/, "", amount)` next to `lib/parse.awk:5`. Do not loosen the regex.
- **How to test:** Feed a small CSV with `id;date;payee;amount` rows containing `"1,204.50"`, `"-2,310.00"` and a plain `"12.00"` through `sh bin/ingest.sh <dir> <outdir>` and check that the sum includes all of them. Then rerun the `parse` stage on the 2026-11-30 data if it is available (the batch files are deleted, so this cannot be done on the original data).
- **Caveat on the fix:** Make sure a comma in the amount is only treated as a thousands separator and not as a decimal comma. All nine samples use `.` for decimals, so that is consistent.

## Open questions
- The original batch files are deleted, so I could not confirm the raw bytes of the 9 rows. The fix should be checked against the bank's line detail if it is available.
- The 36 `bad date ""` / `empty id` drops (`parse`) are not in the bank total gap. The bank figure matches without them, so they appear to be correctly excluded, but I did not verify each row.
- Whether other amount formats are affected (for example `€`, `$`, or spaces inside the number) cannot be settled from this log. Only the nine comma cases were seen, and the log has no other `is not a number` rows.

## Where to look first
1. `lib/parse.awk` lines 4–5 and 14. This is where amounts are trimmed and validated, and where the fix belongs.
2. `bin/ingest.sh` lines 11–15. This is the pipeline order (clean → parse → dedupe → sum). It shows parse runs before dedupe, so parse drops are never reconciled against dedupe.
3. `logs/ingest-2026-11-30.log`, the nine lines listed in Observation 1 and the final summary at lines 2768–2770.

## Not examined
- `lib/clean.awk`, `lib/dedupe.awk` and `lib/sum.awk` were read but not tested. They looked correct: clean only removes CRs, headers and blanks; dedupe keys on `$1`; sum adds `$3`. The 374 dedupe drops were not checked row by row.
- I did not run the pipeline. The batch files are gone and the task says not to change files, so I worked only from reading the scripts and the log.
- I did not examine the other ERROR/WARN noise (cache, mirror, HTTP 503 upload) in depth. It does not change the totals in the summary lines, but I did not verify that it has no side effect on the batch content.
- `bin/ingest.sh` uses `set -eu` without `pipefail`, so an awk failure in an earlier stage could go unnoticed. I did not verify this, and it does not explain this discrepancy because the stages run and the totals reconcile.
