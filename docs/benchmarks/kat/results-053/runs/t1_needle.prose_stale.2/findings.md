# Findings: 2026-11-30 ledger total is low by 19522.25

## Summary

Root cause is proven by the log: `lib/parse.awk` rejects any amount written with a thousands separator (e.g. `1,204.50`). Nine such rows were dropped on 2026-11-30, and their amounts add up to exactly 19522.25, which is the gap between the bank (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`. No file in the repo was changed.

## Observations

Most important first.

1. **The nine dropped comma-amount rows sum to exactly the gap.** Each is logged as a WARN with its amount. Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25. Bank 1482913.27 − ours 1463391.02 = 19522.25.
   - `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `2026-11-30T02:08:42Z WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611`: `2026-11-30T02:15:51Z WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754`: `2026-11-30T02:19:17Z WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025`: `2026-11-30T02:26:30Z WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203`: `2026-11-30T02:31:12Z WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `2026-11-30T02:37:45Z WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605`: `2026-11-30T02:41:30Z WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786`: `2026-11-30T02:46:45Z WARN  parse   row=78 dropped: amount "2,017.48" is not a number`
   - `grep 'is not a number'` returns exactly these 9 lines.

2. **The offending check is in `lib/parse.awk`.** Line 14 only accepts plain digits with an optional decimal part, and nothing strips commas before it. Line 5 only trims whitespace.
   - `lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   - `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   - `lib/parse.awk:15`: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`

3. **Row accounting reconciles exactly.** The final line reports `rows_read=48685` and `records=48266`, a difference of 419. The WARN lines account for all of them: 374 dedupe drops + 36 parse drops for bad date or empty id + 9 comma-amount drops = 419.
   - `logs/ingest-2026-11-30.log:2768`: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   - `logs/ingest-2026-11-30.log:2770`: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   - Counts: `WARN  dedupe` = 374; `WARN  parse ... dropped: (bad date|empty id)` = 36; `is not a number` = 9.

4. **Pipeline order.** `bin/ingest.sh` runs clean → parse → dedupe → sum, so the parse step is where comma amounts are lost before the sum ever sees them.
   - `bin/ingest.sh:13`: `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`
   - `bin/ingest.sh:15`: `  | awk -f "$here/lib/sum.awk" > "$out/totals.txt"`

5. **The sum itself is fine.** `total += $3` adds whatever parse emits. It does nothing to reject or alter values.
   - `lib/sum.awk:4`: `  total += $3`

6. **The README does not mention thousands separators.** It says rows are "cleaned, parsed and validated" and that ids are unique across batches, but it describes no amount format.
   - `README.md:7-8`: `Every \`*.csv\` in the batch folder is semicolon-separated (\`id;date;payee;amount\`,` / `one header line). Rows are cleaned, parsed and validated, duplicates (the bank's`

7. **Dedupe is probably not the cause.** It drops 374 rows by id, and the comma rows account for the entire gap without any dedupe involvement. The README says ids are unique across batches, which the dedupe relies on.
   - `lib/dedupe.awk:5`: `  if (seen[id]++) {`
   - Example: `logs/ingest-2026-11-30.log:16`: `2026-11-30T02:00:29Z WARN  dedupe  id=TX-101286 dropped: duplicate id`

8. **Log noise, probably unrelated.** Many `ERROR cache stale entry evicted` and `ERROR upload archive returned HTTP 503` lines appear. Nothing in the repo handles cache or upload, and nothing in the log ties them to row counts or totals.
   - `logs/ingest-2026-11-30.log:19`: `2026-11-30T02:00:30Z ERROR cache   stale entry evicted key=batch-0002 age=3963s`
   - `logs/ingest-2026-11-30.log:70`: `2026-11-30T02:01:52Z ERROR upload  archive returned HTTP 503, will retry in 30s`

## Hypotheses

- **H1 (strong, consistent with all evidence):** `parse.awk` should strip thousands separators from `amount` before validating it. Adding `gsub(/,/, "", amount)` after line 5 would make the nine rows parse, and the run would total 1482913.27 if the bank's figure is the complete set.
  - Test without the batch files: build a small CSV with `TX-1;2026-11-30;x;1,204.50`, run `sh bin/ingest.sh <dir> <outdir>`, and confirm `total` includes 1204.50 and no "not a number" WARN appears. Needs a scratch directory outside the repo.
  - Also check whether `"-"` signs or currency symbols, which the regex also rejects, appear anywhere. None are in this log.
- **H2 (weaker):** Dedupe may wrongly drop real transactions that share an id. Nothing in the log contradicts that, but the exact match in observation 1 makes it unlikely to matter for this night.

## Open questions

- Is the bank's 1482913.27 exactly the set of non-duplicate rows including the nine comma rows? The arithmetic says yes, but the bank statement and the batch files are not available to confirm it row by row.
- Do the 36 bad-date / empty-id drops reflect genuinely invalid rows, or is the bank also sending data we should keep? The bank total matches without them, so they are most likely correctly excluded.
- Are there other amount formats in the bank feed (for example parentheses for negatives, or a European decimal comma) that would fail the same way on other nights? None appear in this log.
- Should a rejected amount fail the run instead of being a WARN? That is a design choice for the next agent and the user.

## Where to look first

1. `lib/parse.awk` lines 5 and 14: the amount trim and the numeric regex. This is where the fix goes.
2. `logs/ingest-2026-11-30.log` lines 166–1786: the nine `is not a number` WARNs, which carry the exact amounts.
3. `logs/ingest-2026-11-30.log` lines 2768–2770: the sum and the row counts used to reconcile.
4. `README.md` lines 7–10: the documented input format, which should be updated if the fix changes accepted amount formats.

## Not examined

- **Git history:** only one commit exists (`2743133 task t1_needle`), so there is no history of earlier changes to parse.awk.
- **Batch files:** deleted per the README, so per-row amounts can only be checked from the log's WARN lines.
- **Cache, mirror and upload behaviour:** not in this repo. I looked only at the log lines and assumed they do not change totals, based on the exact reconciliation.
- **Tests:** none found in the repo (no test files in the Glob listing), so the fix will need a hand-built sample to verify.
- **Lines 2000–2767 of the log:** I read the summary lines and used grep for WARN/ERROR/progress rather than reading every line, but the reconciliation covers the whole file (260 accepted/dropped lines, counts above).
