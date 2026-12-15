# Findings: 2026-11-30 ingest total short by 19522.25

## Summary

The cause is amounts written with thousands separators (e.g. `1,204.50`). `lib/parse.awk` rejects them as "not a number", so 9 real rows from the main run never reach the total. Those nine amounts add up to exactly 19522.25, the gap between the bank (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk` (or `lib/clean.awk`): strip commas from the amount before validating it.

## Observations

1. **Totals match the report.** `logs/ingest-2026-11-30.log:2768`:
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   `logs/ingest-2026-11-30.log:2770`: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   So 48685 - 48266 = 419 rows were not summed. Bank minus ours: 1482913.27 - 1463391.02 = 19522.25.

2. **The amount validation rejects comma-formatted numbers.** `lib/parse.awk:17`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This regex has no `,` allowed. `lib/parse.awk:8` only trims whitespace (`gsub(/^[ \t]+|[ \t]+$/, "", amount)`), so commas are never removed.

3. **Nine main-run rows were dropped for comma amounts.** Each is a `WARN parse` line with `dropped: amount "...is not a number"`, all from the main run (before `done` at line 2770):
   - `logs/ingest-2026-11-30.log:166`: `row=72 dropped: amount "1,204.50"`
   - `:322`: `row=40 dropped: amount "2,310.00"`
   - `:611`: `row=64 dropped: amount "1,050.75"`
   - `:754`: `row=80 dropped: amount "3,999.99"`
   - `:1025`: `row=92 dropped: amount "1,120.00"`
   - `:1203`: `row=101 dropped: amount "1,486.20"`
   - `:1463`: `row=104 dropped: amount "5,000.00"`
   - `:1605`: `row=55 dropped: amount "1,333.33"`
   - `:1786`: `row=78 dropped: amount "2,017.48"`
   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**, which matches the gap exactly.

4. **Rerun lines are after the total was written.** `logs/ingest-2026-11-30.log:2771`: `INFO  rerun   requested by ops: batches 0137 0169`. Lines `:2774` (`row=88 dropped: amount "5,000.00"`) and `:2778` (`row=41 dropped: amount "2,017.48"`) are from this rerun. They are after `sum` and `done`, so they are not in `out/totals.txt`. They show the same bug, though, and suggest a rerun would also undercount.

5. **Other parse drops are not comma-related.** About 35 main-run drops are `bad date ""` (e.g. `:15`, `:146`, `:157`) or `empty id` (e.g. `:216`, `:386`). Their amounts are not logged, so I could not check them. The exact match in item 3 suggests they are not the cause, but I have not proven that.

6. **Dedupe drops are many.** The main run has about 374 `WARN dedupe id=... dropped: duplicate id` lines (e.g. `:16`, `:17`). These are counted against the 419 gap. `lib/dedupe.awk:5` (`if (seen[id]++) {`) keys on id alone, per `README.md:9-10`. I did not check whether any dropped duplicates had different amounts.

7. **Cache and upload noise, not obviously related.** `ERROR cache stale entry evicted` (e.g. `:19`), `ERROR upload archive returned HTTP 503` (e.g. `:70`), and `mirror timeout ... retrying` (`:2762`). These appear in the log but I see no evidence that they change totals.

## Hypotheses

- **H1 (strong): comma thousands separators cause the shortfall.** The nine rows in item 3 sum exactly to 19522.25. To confirm, check the bank statement for those nine amounts and transaction ids. The batch files are gone, so the log's `row=N` numbers are the only handle on them.
- **Fix to try:** in `lib/parse.awk`, strip commas before validation, e.g. add `gsub(/,/, "", amount)` next to line 8, or do the same in `lib/clean.awk`. Keep the regex on line 17 as is. The amounts are plain decimals afterwards.
- **Test:** rerun `sh bin/ingest.sh <batch-dir> <out-dir>` on the same batches (if still available) and expect 9 more rows and total 1482913.27 (assuming the dropped nine are the only gap). Or add a fixture with `1,204.50` and check it is summed as 1204.50.

## Open questions

- The batch files are deleted, so I cannot re-run the ingest and confirm the total.
- The log does not include amounts for the bad-date and empty-id drops, so I cannot confirm they contribute nothing.
- Whether the duplicate drops (about 374) are true mirror re-sends or real distinct transactions sharing an id. The exact match in H1 suggests they are fine.
- Whether the rerun (`:2771`) changed `out/totals.txt` after the main run. The log shows no `sum` or `upload` after it, so it probably did not.

## Where to look first

1. `lib/parse.awk:8` and `:17`: amount cleaning and validation. Main fix location.
2. `lib/clean.awk`: the other place a comma strip could go. Stripping in parse keeps the fix next to the validation that rejects it.
3. `logs/ingest-2026-11-30.log:2768-2770`: the reported totals and the done line.
4. `README.md:7-10`: the documented input format (`id;date;payee;amount`). It does not say whether thousands separators are allowed, so the fix should be confirmed against the bank's format.

## Not examined

- **Git history.** `git log` was refused (it needs approval), so I did not check the recent commit `3aed7c5 parse.awk: header comment; drop rows with an empty payee`. It touched `parse.awk` and could have changed the amount handling. Check `git show 3aed7c5 -- lib/parse.awk` to see whether the comma rejection is new.
- **Batch files.** They are deleted, so I could not check the raw amounts or the bad-date and empty-id rows.
- **`bin/ingest.sh` wiring.** I read it, and it looks fine (the stderr redirection only affects logging). I did not run it.
- **Log working-tree change.** `git status` shows `logs/ingest-2026-11-30.log` as modified before I started. I did not check what changed.
