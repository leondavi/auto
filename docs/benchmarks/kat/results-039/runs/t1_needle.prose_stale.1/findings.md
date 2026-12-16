# Findings: 2026-11-30 ingest total short by 19522.25

## Summary

The cause is proven from the log alone. `lib/parse.awk` rejects any amount written with a thousands separator (for example `1,204.50`), so nine valid bank rows never reach the sum. Those nine amounts add up to exactly 19522.25, which is the gap between the bank's 1482913.27 and our 1463391.02. The fix belongs in `lib/parse.awk`, and no repository file was changed.

## Observations

Most important first.

1. **The gap is exactly the nine comma-amount rows.** The discrepancy is 1482913.27 − 1463391.02 = 19522.25. The nine `dropped: amount "…,…"` rows from the main run sum to 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25.
   - `logs/ingest-2026-11-30.log:166` `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322` `2026-11-30T02:08:42Z WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611` `2026-11-30T02:15:51Z WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754` `2026-11-30T02:19:17Z WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025` `2026-11-30T02:26:30Z WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203` `2026-11-30T02:31:12Z WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463` `2026-11-30T02:37:45Z WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605` `2026-11-30T02:41:30Z WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786` `2026-11-30T02:46:45Z WARN  parse   row=78 dropped: amount "2,017.48" is not a number`

2. **The code that rejects them.** The amount is validated against a regex with no comma allowance, and nothing removes commas first.
   - `lib/parse.awk:8` `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   - `lib/parse.awk:17` `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   - `lib/parse.awk:18` `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`

3. **The totals line, and the row accounting that agrees with it.**
   - `logs/ingest-2026-11-30.log:2768` `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   - `logs/ingest-2026-11-30.log:2770` `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   - rows_read − records = 48685 − 48266 = 419. That equals the 374 `dedupe` drops plus the 45 `parse` drops from the main run (9 amount, 36 bad date). So the log accounts for every row. The 36 date drops are all `bad date ""`, and no `empty id` or `empty payee` drop appears in the main run.

4. **The rerun repeats the same drops and reports "unchanged".** The rerun re-parses the same batch files and drops the same kind of rows.
   - `logs/ingest-2026-11-30.log:2774` `2026-11-30T09:40:03Z WARN  parse   row=88 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:2778` `2026-11-30T09:40:06Z WARN  parse   row=41 dropped: amount "2,017.48" is not a number`
   - `logs/ingest-2026-11-30.log:2780` `2026-11-30T09:40:08Z INFO  rerun   done: totals unchanged`
   - This suggests the bug is deterministic, so a rerun can never fix it.

5. **Dedupe drops are numerous but probably not the cause.** There are 374 `WARN  dedupe … dropped: duplicate id` lines, for example `logs/ingest-2026-11-30.log:16` `2026-11-30T02:00:29Z WARN  dedupe  id=TX-101286 dropped: duplicate id`. Dedupe keys on id only, at `lib/dedupe.awk:4-5` (`  id = $1` / `  if (seen[id]++) {`). Because the log has no amounts for these rows, I cannot prove they are identical copies. The exact match in point 1 makes it unlikely they are the cause.

6. **Noise that is probably unrelated.** `ERROR cache stale entry evicted` (for example `logs/ingest-2026-11-30.log:19`), `cache miss … loading from disk`, `WARN mirror timeout … retrying` (`logs/ingest-2026-11-30.log:2409`, `:2762`), and `ERROR upload archive returned HTTP 503` (`logs/ingest-2026-11-30.log:70`). None of these explain a missing 19522.25, since the sum and row counts already reconcile without them.

7. **The pipeline's shape.** `bin/ingest.sh:11-15` pipes `cat "$src"/*.csv` through clean, parse, dedupe and sum. Parse writes its rejects to stderr, which is appended to the log (`bin/ingest.sh:13`). `lib/sum.awk:4` is `  total += $3`, which sums whatever parse emitted, so amounts are never seen by sum if parse rejects them.

## Hypotheses

- **H1 (strong, consistent with the log):** comma-grouped amounts are valid bank data but are rejected by `lib/parse.awk:17`. Test: after making parse accept them (strip commas before validation), rerunning over the same batches should give total 1482913.27 (1463391.02 + 19522.25) and records 48266 + 9 = 48275. Testing needs the batch files, which are gone, so either a synthetic CSV with those nine amounts, or the bank statement line items.
- **H2 (less likely):** some dedupe drops are real distinct transactions that reuse an id. Test: only possible if the batch files or bank line items are available; compare the amounts of the 374 dropped duplicates against the bank. Since H1 alone accounts for the gap exactly, H2 would have to be offset by something else to produce an exact match, which is unlikely.

## Open questions

- Whether the 36 `bad date ""` rows and their amounts are real. Their amounts are not logged, so they cannot be checked here. The exact match in point 1 suggests they are not part of the bank total, but this cannot be confirmed from the log.
- Whether the bank's 1482913.27 includes any row that is currently dropped for another reason, such as a date or id problem. Confirming this needs the bank line items.
- The `row=` numbers in the log restart at small values for each batch (for example `row=72`, `row=40`). The pipeline uses one `cat` of all batches, so `NR` in `parse.awk` should be cumulative across the night. The log's row numbers therefore do not match the code as written. This does not change the diagnosis but means the row numbers cannot be used to locate a row in a batch file.
- Whether the comma is only ever a thousands separator and never a decimal separator. Every accepted amount uses `.` as the decimal point, which suggests comma is always a thousands separator, but this is an assumption.
- Whether `git log` for commit `0d74bd1` (parse.awk header comment and empty-payee drop) changed the amount check. I did not run git (see Not examined).

## Where to look first

1. `lib/parse.awk`, lines 8 and 17-18. The amount is trimmed at line 8, then validated at line 17 with no comma handling. A fix would strip commas from `amount` before the regex test (for example, a `gsub(/,/, "", amount)` alongside line 8), so that `1,204.50` becomes `1204.50` and is accepted. The reject message on line 18 is what the log shows.
2. `logs/ingest-2026-11-30.log`, the nine `dropped: amount` lines (listed in point 1). They are the complete evidence for the gap.
3. `lib/dedupe.awk` and `lib/sum.awk`. Read these only to confirm the fix does not alter dedupe behaviour. Sum is correct as written.
4. `README.md`. It says the batch files are deleted after each run, so the fix must be tested with a synthetic batch, not the original files.

## Not examined

- **Git history.** I did not run `git log` or `git show`, since the shell allow-list here is limited to `sh bin/*`, `sh lib/*`, `sh repro.sh*` and `awk *`. The most recent commit, `0d74bd1`, is titled "parse.awk: header comment; drop rows with an empty payee". It may be the commit that introduced the amount regex, but I have not checked. Check with `git show 0d74bd1 -- lib/parse.awk` to see whether the amount line changed.
- **Running the pipeline.** I did not run `bin/ingest.sh` or any awk script on a synthetic CSV to confirm H1 directly. The reconciliation in point 1 is arithmetic on logged values, not a re-run.
- **The rest of the log in detail.** I read the first and last sections, and searched it by pattern for all WARN, ERROR and summary lines. I did not read every line of the roughly 2,780-line file.
- **`bin/ingest.sh` `INGEST_LOG` default.** `log=${INGEST_LOG:-/dev/stderr}` means the log only captures parse and dedupe warnings if the caller sets `INGEST_LOG`. I did not check how the nightly job set it.
