# Findings: 2026-11-30 ledger undercount

## Summary

The shortfall (1482913.27 bank − 1463391.02 ours = **19522.25**) is exactly the sum of the nine rows the parser rejected because their amounts used a thousands separator (`"1,204.50"`, `"5,000.00"`, etc.). `lib/parse.awk` does not accept commas in amounts, so those valid transactions were dropped before the sum. The fix belongs in `lib/parse.awk`. No repository file was changed.

## Observations

Most important first.

1. **The rejected rows sum to the gap.** `logs/ingest-2026-11-30.log` has nine `not a number` drops in the main run (before the `sum` line at 03:11:40):
   - `:166` `row=72 amount "1,204.50"` = 1204.50
   - `:322` `row=40 amount "2,310.00"` = 2310.00
   - `:611` `row=64 amount "1,050.75"` = 1050.75
   - `:754` `row=80 amount "3,999.99"` = 3999.99
   - `:1025` `row=92 amount "1,120.00"` = 1120.00
   - `:1203` `row=101 amount "1,486.20"` = 1486.20
   - `:1463` `row=104 amount "5,000.00"` = 5000.00
   - `:1605` `row=55 amount "1,333.33"` = 1333.33
   - `:1786` `row=78 amount "2,017.48"` = 2017.48

   Sum = 19522.25 = 1482913.27 − 1463391.02. The gap matches exactly.

2. **The reported total came from this run.** `logs/ingest-2026-11-30.log:2768`: `INFO  sum     total=1463391.02 records=48266`. `:2769` says `upload  out/totals.txt archived`, and `:2770` says `done    exit=0 rows_read=48685`.

3. **The parser rule that rejects them.** `lib/parse.awk:8` (`gsub(/^[ \t]+|[ \t]+$/, "", amount)`) only trims spaces and tabs. `lib/parse.awk:17`:
   `if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This pattern has no comma allowance, so `1,204.50` fails and the row is dropped with the WARN at `lib/parse.awk:18`.

4. **The rerun does not fix it.** `logs/ingest-2026-11-30.log:2771-2780` is an ops rerun of batches 0137 and 0169. It logs the same comma drops (`:2774` `"5,000.00"`, `:2778` `"2,017.48"`) and ends with `rerun done: totals unchanged`. The rerun reproduces the bug, so it is not evidence of a correct total.

5. **Other drops are not the cause.** The log shows `bad date ""` (for example `:15`, `:146`, `:157`), `empty id` (`:216`, `:386`), and dedupe drops (`:16-18`). The nine comma rows account for the entire gap to the cent, so these do not appear to be the cause. Their amounts are not logged, so this is inferred from the exact match, not directly proven.

6. **Pipeline structure.** `bin/ingest.sh:11-15` runs `cat *.csv | clean.awk | parse.awk | dedupe.awk | sum.awk > out/totals.txt`. Parse drops go to stderr, which is appended to the log (`bin/ingest.sh:13`). `lib/sum.awk:4` does `total += $3` (plain numeric; a comma amount would parse as 1 in awk, so an unfixed "1,204.50" would not be summed correctly even if it got through).

7. **Unrelated log noise.** `ERROR cache stale entry evicted` lines, `upload archive returned HTTP 503` lines, and `mirror timeout` lines appear through the run. They do not seem related to the undercount (the amounts match without them), but I did not confirm that the 503 retries did not affect the upload.

## Hypotheses

- **H1 (strong):** Amounts with thousands separators are rejected by `lib/parse.awk:17` and silently dropped (logged only as WARN on stderr). Test: after a fix, re-run on any batch that contains these rows, or on synthetic input. The batch files are gone, so a direct test needs a constructed CSV such as `id;2026-11-30;payee;1,204.50` plus a normal row, and check `total` increases by 1204.50.
- **Fix direction (for the next agent):** In `lib/parse.awk`, strip commas from the amount before validation (for example, `gsub(/,/, "", amount)` after line 8). Keep the regex at line 17 strict otherwise, so non-numeric junk is still rejected. Check that the edit does not affect `lib/sum.awk` (it reads field 3 already cleaned by `print id, date, amount`).
- **H2 (weak):** `lib/sum.awk` uses `%.2f` and `+=`, so float drift is possible, but the exact cent match to H1 makes this unlikely to be the cause.

## Open questions

- Did any of the `bad date ""` or `empty id` rows carry real amounts that should have counted? The log does not record their amounts. If they did, the total would be off by more than the nine comma rows, which the exact match argues against.
- Whether the dropped rows were all legitimate transactions (not duplicates or junk). The comma rows look legitimate (they match the bank's total exactly), but this is inferred.
- Whether the bank file has comma-formatted amounts in other places (for example, in negative amounts such as `-1,000.00`). The regex at `lib/parse.awk:17` allows a leading `-`, so the fix should cover that case too.

## Where to look first

1. `lib/parse.awk:8` and `lib/parse.awk:17`. This is where the fix belongs: accept thousands separators in the amount.
2. `logs/ingest-2026-11-30.log:166-1786` and `:2768`. The nine rejected rows and the reported total.
3. `bin/ingest.sh:11-15`, to confirm the pipeline order (cleaning, parsing, dedupe, sum).
4. `README.md:7-12`. States the expected format (`id;date;payee;amount`), not whether thousands separators are allowed. It does not mention commas, so the intended behaviour is not documented either way.

## Not examined

- **Git history:** I tried `git show 763511d -- lib/parse.awk` to see whether the last commit ("drop rows with an empty payee") changed the amount regex. The command was refused (it required approval). I did not check other git commands for the same reason. The recent commit could have changed parse.awk's validation, so the next agent should check `git log -p -- lib/parse.awk` if it is available.
- **The raw batch CSVs:** deleted per the README, so I could not confirm the exact input format.
- **`lib/clean.awk` and `lib/dedupe.awk`:** read in full, but not traced against the logs beyond the dedupe WARN lines.
- **The full log:** about 2780 lines. I searched for WARN, ERROR, INFO summary, and "not a number" lines. I did not read every DEBUG line.
