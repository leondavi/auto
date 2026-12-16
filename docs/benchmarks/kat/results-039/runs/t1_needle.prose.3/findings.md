# Findings: 2026-11-30 ledger total is low by 19522.25

## Summary

The cause is that `lib/parse.awk` rejects amounts written with a thousands separator (for example `1,204.50`). It drops them as "not a number", so they never reach the total. Nine such rows in the 2026-11-30 run sum to exactly 19522.25, which is the reported gap (1482913.27 − 1463391.02). The fix belongs in `lib/parse.awk`.

## Observations

1. **The validation regex rejects commas.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   Only plain digits with an optional minus and decimal part pass. Nothing strips `,` from the amount before this check. Line 5 only trims spaces and tabs: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`.

2. **The rejected rows are logged, but only as WARN lines.** `lib/parse.awk:15`:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   `bin/ingest.sh:13` sends stderr to the log: `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`
   The log therefore contains these lines (all nine that have a comma amount):
   - `logs/ingest-2026-11-30.log:166` `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322` `WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611` `WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754` `WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025` `WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203` `WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463` `WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605` `WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786` `WARN  parse   row=78 dropped: amount "2,017.48" is not a number`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**. That equals 1482913.27 − 1463391.02 exactly.

3. **The run completed with exit 0 and no alert.** `logs/ingest-2026-11-30.log:2768-2770`:
   - `INFO  sum     total=1463391.02 records=48266`
   - `INFO  upload  out/totals.txt archived`
   - `INFO  done    exit=0 rows_read=48685`

   Read − accepted = 48685 − 48266 = 419 dropped rows. That is 374 dedupe drops plus 45 parse drops. The count of dropped rows is never summed or flagged.

4. **Dedupe drops are logged but not in the gap.** `lib/dedupe.awk:6` prints `WARN  dedupe  id=... dropped: duplicate id`. The log has 374 such lines (for example `logs/ingest-2026-11-30.log:2753` and `:2754`). README.md:8-10 says these are the bank's mirror re-sends and that ids are unique across batches. The gap is fully explained by the comma rows alone, so the dedupe drops do not appear to be the cause.

5. **Empty-date and empty-id drops are logged.** `lib/parse.awk:7` (empty id) and `lib/parse.awk:11` (bad date). Examples: `logs/ingest-2026-11-30.log:15` `bad date ""` and `:216` `empty id`. These are rows with a blank field, not comma amounts. The gap arithmetic suggests they are not contributing to the discrepancy, but this is inference from the totals; the batch files are gone, so I could not confirm their amounts.

6. **The README is the only documentation of intent.** README.md:7-8 says rows are "cleaned, parsed and validated" and that the total is written to `out/totals.txt`. It does not say what format amounts should be in.

## Hypotheses

- **H1 (strong, consistent with all evidence):** parse.awk does not accept thousands separators. Stripping `,` from `amount` before line 14's check (or removing `,` from the amount in the same place as line 5) would recover the nine rows.
  - Test: `awk` on a constructed line such as `TX-1;2026-11-30;x;1,204.50` through `lib/clean.awk`, `lib/parse.awk`. Expect the WARN and no output row. After a fix, expect `TX-1 2026-11-30 1204.50`.
  - Test against the log: the nine amounts above sum to the gap exactly, which is strong evidence on its own.
- **H2 (less likely):** other amount formats (currency symbols, parentheses for negatives, trailing minus) also fail the regex. The log contains none of these, so they are not implicated for this night, but future runs could hit them.

## Open questions

- Whether the bank counts the nine comma-amount rows at the same values. The exact match with 19522.25 strongly suggests yes, but the bank statement itself was not provided.
- Whether the `bad date ""` and `empty id` rows are genuinely invalid or represent a column/format problem upstream. Their amounts are not logged, and the batch files are gone.
- Whether the mirror timeouts (`mirror  timeout after 5000ms` and `upload  archive returned HTTP 503`) affected the batch contents. They are logged as retried, and the row counts reconcile, so I did not find evidence that they did.

## Where to look first

1. `lib/parse.awk:4-5` and `:14`: the amount is trimmed, then validated by a regex that forbids commas. This is where the fix goes.
2. `lib/parse.awk:15`: the WARN message this bug produces; a fix should keep a warning path for truly invalid amounts.
3. `logs/ingest-2026-11-30.log:166-1786`: the nine comma-amount drops and their sum.
4. `bin/ingest.sh:13-15`: confirms that the parse warnings go to the log and that sum/output is unaffected by them.

## Not examined

- `lib/clean.awk`, `lib/sum.awk`: read, no defect found. `sum.awk` does not validate its input, which is fine because parse.awk gates it.
- The 2000+ remaining log lines beyond the grep results: I searched for WARN/ERROR and summary lines rather than reading the full 197 KB log. Routine INFO/DEBUG lines (fetch, chunk, gc) were not examined one by one.
- Behaviour on real batch files: the batch files for this night were deleted, so only the log is evidence. Nothing was run against the repository; I made no changes to any file except this findings file.
