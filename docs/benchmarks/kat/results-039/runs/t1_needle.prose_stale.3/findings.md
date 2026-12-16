# Findings: ledger total short by 19522.25 on 2026-11-30

## Summary

The shortfall is fully explained by 9 rows whose amounts contain a thousands separator (for example `1,204.50`). `lib/parse.awk` rejects any amount that is not a plain number, so those rows are dropped before summing. The 9 dropped amounts add up to exactly 19522.25, which is the gap between the bank total (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`, in the amount handling around lines 8 and 17.

## Observations

Most important first.

1. **The gap equals the sum of the comma-amount rejections (exact match).**
   - Bank total 1482913.27 minus our total 1463391.02 = 19522.25.
   - The 9 main-run rejections, which are the only `is not a number` drops before the `sum` line, are:
     - `logs/ingest-2026-11-30.log:166` `amount "1,204.50"` = 1204.50
     - `logs/ingest-2026-11-30.log:322` `amount "2,310.00"` = 2310.00
     - `logs/ingest-2026-11-30.log:611` `amount "1,050.75"` = 1050.75
     - `logs/ingest-2026-11-30.log:754` `amount "3,999.99"` = 3999.99
     - `logs/ingest-2026-11-30.log:1025` `amount "1,120.00"` = 1120.00
     - `logs/ingest-2026-11-30.log:1203` `amount "1,486.20"` = 1486.20
     - `logs/ingest-2026-11-30.log:1463` `amount "5,000.00"` = 5000.00
     - `logs/ingest-2026-11-30.log:1605` `amount "1,333.33"` = 1333.33
     - `logs/ingest-2026-11-30.log:1786` `amount "2,017.48"` = 2017.48
   - Sum of those 9 = 19522.25.

2. **The rejecting regex** at `lib/parse.awk:17`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   It only accepts digits with an optional dot-decimal part. A comma fails the match, so the row is dropped with the warning `WARN  parse   row=N dropped: amount "..." is not a number`.

3. **Whitespace trimming happens, comma stripping does not.** `lib/parse.awk:8`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   This only trims leading and trailing spaces and tabs. Nothing removes commas before the regex check on line 17.

4. **The run's own counts are consistent with the drops.**
   - `logs/ingest-2026-11-30.log:2768` `INFO  sum     total=1463391.02 records=48266`
   - `logs/ingest-2026-11-30.log:2770` `INFO  done    exit=0 rows_read=48685`
   - 48685 - 48266 = 419 rows dropped in the main run. That equals 374 dedupe drops plus 45 parse drops (the 47 parse-warning lines minus the 2 from the rerun, which come after line 2770).
   - The `done` line reports `exit=0`, and nothing in `bin/ingest.sh` checks dropped rows, so the short total passed without any error.

5. **Dropped-row warnings go only to the log.** `bin/ingest.sh:13-14` sends parse and dedupe warnings to `$log` via `2>>"$log"`, and the sum (`lib/sum.awk`) prints only `total` and `records`. Nobody sees a count of rejected amounts unless they read the log.

6. **The rerun did not re-sum.** `logs/ingest-2026-11-30.log:2771-2780`: ops reran batches 0137 and 0169. Both rerun batches again dropped comma amounts (`:2774` `"5,000.00"`, `:2778` `"2,017.48"`). The rerun ends with `INFO  rerun   done: totals unchanged` (`:2780`), but no total is computed or printed for the rerun, so that line does not show the totals are correct.

7. **Dedupe is probably not the cause.** `lib/dedupe.awk` dropped 374 rows (`dropped: duplicate id`). These are all accounted for in the row count, and the total gap is exactly the comma rows, so the dedupe drops do not appear to have removed any amounts that the bank counted. This is inferred from the arithmetic, not checked against the batch files.

## Hypotheses

- **H1 (main, strongly supported):** `lib/parse.awk:17` rejects thousands-separated amounts. Stripping commas from `amount` before the check (for example `gsub(/,/, "", amount)` after line 8) would have counted these 9 rows and produced 1463391.02 + 19522.25 = 1482913.27.
  - **Test:** build a small CSV with a few comma-formatted amounts and run `sh bin/ingest.sh <dir> <out>` before and after the change. Confirm that `totals.txt` changes by exactly the comma amounts and that no `is not a number` warnings remain for them.
  - **Caveat:** the batch files are gone, so the full 1482913.27 cannot be reproduced locally. The exact-match arithmetic above is the evidence.
- **H2 (secondary, design):** The pipeline silently drops rows and still exits 0. A check that compares `rows_read` with `records`, or prints the count of dropped rows in `sum`, would have made this visible.

## Open questions

- Are the rows with comma amounts meant to be accepted as thousands-separated values? The data shows dot decimals (`1,204.50`), so comma-as-thousands is the likely reading, but the rule is not written in the README. Confirm with whoever owns the bank feed format.
- Could a comma also appear as a decimal separator in other feeds (for example `1204,50`)? Only the thousands form appears in this log, so that is not confirmed.
- Are there other rejection types that could hide value? The parse warnings include `bad date ""`, `empty id`, and `empty payee`. None of these were checked against the bank total, but the exact match suggests they do not contribute.
- The rerun's `totals unchanged` claim (`:2780`) is not backed by any printed total. This was not verified.

## Where to look first

1. `lib/parse.awk:8` and `lib/parse.awk:17`. This is where the amount is trimmed and validated, and where the fix goes.
2. `logs/ingest-2026-11-30.log:2768` and `:2770`. These are the totals and the row accounting.
3. `bin/ingest.sh:13-15`. This shows how parse warnings reach the log and how the pipeline ends.
4. `README.md:7-10`. This states the input format (`id;date;payee;amount`), the dedupe rule, and that ids are unique across batches. It does not mention thousands separators.

## Not examined

- **Git history of `lib/parse.awk`:** a `git log` command was refused in this headless run (the Bash call returned "This command requires approval"). I did not work around it. It would show when the regex was introduced. The most recent commit touching `parse.awk` is `f654ea8` ("parse.awk: header comment; drop rows with an empty payee"), per the session's git status. Whether that commit changed the amount regex was not checked.
- **Batch files:** deleted, as the README says. The exact row contents, and whether any dedupe drop was a true mirror re-send, could not be checked.
- **Other log noise:** `mirror timeout`, `archive returned HTTP 503`, and `cache stale entry evicted` lines appear throughout the log. I looked at them only in the search results. They do not explain the total, since the arithmetic already matches, but I did not verify that they had no effect on batch content.
- **`lib/clean.awk`:** read in full. It strips CRs, headers, and blank lines. It does not touch amounts.
- **`lib/sum.awk`:** read in full. It sums `$3` as a number. The values it receives are already validated, so the comma issue is upstream of it.
