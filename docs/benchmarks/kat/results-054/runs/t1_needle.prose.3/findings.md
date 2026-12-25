# Findings: ledger total short by 19522.25 on 2026-11-30

## Summary

The run's total (1463391.02) is short of the bank's (1482913.27) by exactly 19522.25. That equals the sum of the nine rows the parser rejected because their amounts contain thousands separators (e.g. `1,204.50`). The cause is the amount validation in `lib/parse.awk`, which does not accept commas. Fix belongs in `lib/parse.awk`. No repository file was changed.

## Observations

Most important first.

1. **Final line of the run** (`logs/ingest-2026-11-30.log:2768-2770`):
   - `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   - `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   - 48685 read − 48266 accepted = 419 dropped. Log breakdown: 45 parse WARNs + 374 dedupe WARNs = 419. The counts reconcile.

2. **Nine amounts rejected for thousands separators.** The validation regex is at `lib/parse.awk:14`:
   `if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The log shows the rejections:
   - `logs/ingest-2026-11-30.log:166` `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322` `... amount "2,310.00" ...`
   - `logs/ingest-2026-11-30.log:611` `... amount "1,050.75" ...`
   - `logs/ingest-2026-11-30.log:754` `... amount "3,999.99" ...`
   - `logs/ingest-2026-11-30.log:1025` `... amount "1,120.00" ...`
   - `logs/ingest-2026-11-30.log:1203` `... amount "1,486.20" ...`
   - `logs/ingest-2026-11-30.log:1463` `... amount "5,000.00" ...`
   - `logs/ingest-2026-11-30.log:1605` `... amount "1,333.33" ...`
   - `logs/ingest-2026-11-30.log:1786` `... amount "2,017.48" ...`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**. Bank total − our total = 1482913.27 − 1463391.02 = **19522.25**. Exact match.

3. **The amount is trimmed but not comma-stripped.** `lib/parse.awk:5` is:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   Only whitespace is removed before the regex check on line 14. Nothing removes `,`.

4. **Dedupe is global across batches, keyed on id only.** `lib/dedupe.awk:4-5`:
   `  id = $1`
   `  if (seen[id]++) {`
   374 dedupe drops (`WARN  dedupe  id=TX-... dropped: duplicate id`) happened. The bank total matches exactly once the nine comma rows are added back and no dedupe drops are reversed. So the dedupe drops look correct and should stay. This is inference from the exact match, not verified against the bank's transaction list.

5. **Other parse drops (36 rows)** were `bad date ""` (27 rows, e.g. `logs/ingest-2026-11-30.log:15`, `:146`) and `empty id` (9 rows, e.g. `logs/ingest-2026-11-30.log:216`). The log does not record their amounts. Since the exact match is already explained by the nine comma rows, these 36 are presumably not in the bank's total. Treat that as an assumption.

6. **Batch file and log header fields.** `bin/ingest.sh:13` pipes parse stderr into the log (`2>>"$log"`), and `bin/ingest.sh:15` writes `out/totals.txt`. The batch CSVs are not in the repo; the README says they are deleted after each run (`README.md:12`).

7. **Unrelated log noise.** Mirror timeouts (`logs/ingest-2026-11-30.log:682`, `:2762`), `upload ... HTTP 503` (`:685`, `:729`), and `cache stale entry evicted` (`:686`, `:720`) appear. Nothing in the totals path suggests they changed the sum; the record count reconciles without them. Not proven irrelevant.

## Hypotheses

- **H1 (strong, supported by the exact match):** Amounts written with thousands separators are rejected in `lib/parse.awk:14` and silently lost (only a WARN). The fix is to strip commas from `amount` before the regex, e.g. adding `gsub(/,/, "", amount)` after `lib/parse.awk:5`. Strip before validation, not after.
  - Test: feed a small CSV containing `1,204.50` and check it is accepted as `1204.50`. Confirm `-1,234.00` also works if negatives are possible, and that plain amounts are unchanged.
- **H2 (not tested):** Recovering the lost money for 2026-11-30 does not need the batch files. The nine amounts and their row numbers are in the log, so they can be re-added manually (`19522.25`). The ids of those nine rows are not in the log, so they cannot be checked against the dedupe set.

## Open questions

- Are the nine comma rows' ids in the dedupe set from another batch? Not knowable from the log: the WARN lines for parse rejects do not include ids. If the same transaction appears in two batches with one copy comma-formatted, the fix could change dedupe behaviour. Worth a check against the next run's data.
- Do the 27 `bad date ""` and 9 `empty id` rows carry real money? The bank total says no net effect, but I did not confirm this against bank records.
- Is `bank total 1482913.27` computed on the same record set (dedupe applied)? Assumed, consistent with the exact match.

## Where to look first

1. `lib/parse.awk:4-5` and `:14`: amount normalization and validation. The fix goes here.
2. `lib/dedupe.awk:4-5`: keep as-is unless the question above shows duplicate-id collisions.
3. `logs/ingest-2026-11-30.log:2768-2770`: the reported totals and counts to match after the fix.
4. `README.md:7-10`: describes the format as `id;date;payee;amount` and does not mention thousands separators. The fix may need a doc note.

## Not examined

- `.git` history: the repo has one commit (`87833c3 task t1_needle`), so there is no history to compare.
- No test harness or fixtures exist in the repo; I did not run the scripts. Only reading and log analysis were done.
- Batch CSVs are absent, so raw row content and the nine rows' ids are unavailable.
- Mirror and upload errors in the log were not traced in detail; they do not appear to affect the total.
