# Findings: 2026-11-30 ledger total is low by 19522.25

## Summary

The under-count is caused by `lib/parse.awk` rejecting every amount that contains a thousands separator (e.g. `1,204.50`) and dropping the row. Nine such rows in the log sum to exactly 19522.25, which equals the gap 1482913.27 − 1463391.02. The fix belongs in `lib/parse.awk`. No repository file was changed; the fix has not been run, because the batch files are gone and I was not allowed to create fixtures.

## Observations

Most important first. All line numbers are from the log or source as it exists now.

1. **Nine comma-amount drops sum exactly to the gap.** `logs/ingest-2026-11-30.log` has exactly 9 lines matching `amount "`. Each is a `WARN  parse` line:
   - `:166` `dropped: amount "1,204.50" is not a number`
   - `:322` `dropped: amount "2,310.00" is not a number`
   - `:611` `dropped: amount "1,050.75" is not a number`
   - `:754` `dropped: amount "3,999.99" is not a number`
   - `:1025` `dropped: amount "1,120.00" is not a number`
   - `:1203` `dropped: amount "1,486.20" is not a number`
   - `:1463` `dropped: amount "5,000.00" is not a number`
   - `:1605` `dropped: amount "1,333.33" is not a number`
   - `:1786` `dropped: amount "2,017.48" is not a number`

   Sum (checked by hand): 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**. Gap: 1482913.27 − 1463391.02 = **19522.25**. Exact match.

2. **The rejecting line.** `lib/parse.awk:14`:
   ```
     if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {
   ```
   No comma is allowed. `lib/parse.awk:5` is `gsub(/^[ \t]+|[ \t]+$/, "", amount)`, which strips only whitespace, so the comma survives to line 14. The warning is at `lib/parse.awk:15`.
   I checked this in awk: `"1,204.50"` fails the regex (0); after `gsub(/,/,"",b)` it passes (1) and becomes `1204.50`.

3. **Run totals reconcile with the drop counts.** `logs/ingest-2026-11-30.log:2768` is `INFO  sum     total=1463391.02 records=48266`. `:2770` is `INFO  done    exit=0 rows_read=48685`. So 48685 − 48266 = 419 rows not summed. Breakdown from grep over the whole log:
   - 374 `dedupe` lines (`WARN  dedupe  id=... dropped: duplicate id`)
   - 36 parse drops: 29 `bad date ""` plus 7 `empty id` (counted by hand from the grep output)
   - 9 comma-amount drops (above)
   - 374 + 36 + 9 = 419 ✔

4. **Parse drops are only warnings; the run exits 0.** `bin/ingest.sh:13` sends parse stderr to `$log` (`2>>"$log"`), and the pipeline continues. `:2770` `done exit=0` confirms nothing failed the run. `bin/ingest.sh:9` defaults `log` to `/dev/stderr` unless `INGEST_LOG` is set.

5. **`sum.awk` is not at fault.** `lib/sum.awk:4` is `total += $3`, and `:8` is `printf "total %.2f\n", total`. It only sums rows that reach it.

6. **Dedupe is probably correct.** `lib/dedupe.awk:5` is `if (seen[id]++) {`. `README.md:8-10` says the bank mirror re-sends rows and "Transaction ids are unique across all batches." The arithmetic does not need the 374 dedupe drops to be added back: the bank figure matches exactly with only the nine comma rows added.

7. **Unrelated log noise.** `ERROR cache stale entry evicted` (e.g. `:19`, `:49`), `ERROR upload archive returned HTTP 503` (e.g. `:70`, `:80`), and `WARN mirror timeout` appear throughout. Nothing ties them to the totals.

## Hypotheses

- **H1 (strong, most likely the whole cause): thousands separators.** `parse.awk:14` rejects `,`. Fix: remove thousands separators before the regex check, e.g. insert after line 5:
  ```
    gsub(/,/, "", amount)
  ```
  Or stricter: only accept a comma in a thousands position, i.e. change the validation to accept `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` or `^-?[0-9]+(,[0-9]{3})*(\.[0-9]+)?$`, and strip commas after it passes. The stricter form keeps `1,5` (European decimal) rejected rather than silently turned into `15`.
  **Test (not run):** a fixture batch dir containing one `.csv` with header `id;date;payee;amount` and rows such as `TX-1;2026-11-30;X;1,204.50`, `TX-2;2026-11-30;X;1204.50`, `TX-3;2026-11-30;X;-1,000.00`, and `TX-4;2026-11-30;X;1,5`. Run `sh bin/ingest.sh <fixture-dir> <out-dir-outside-repo>`. Before the fix, TX-1 and TX-3 are dropped with `parse.awk:15`. After the fix, totals should be 1204.50 + 1204.50 − 1000.00 = 1409.00 for the first three, and TX-4 should still be dropped if the stricter regex is used.

- **H2 (not needed for the gap): dedupe.** Not implicated by the arithmetic. It could only matter if dedupe dropped a row with a different amount than the kept one. Checking would need the batch files, which are deleted.

## Open questions

- **29 rows with empty date (`bad date ""`) and 7 with empty id.** Not discussed in the earlier notes. The arithmetic shows they contribute zero to the gap, but only if they are real non-amount junk. If any of them carry a real amount, the bank total would disagree again after the comma fix. Check after the fix: the total should equal 1482913.27 exactly. If it does not, look at these 36 rows first; the log does not record their amounts.
- Is `,` always a thousands separator in the bank feed? `.50`, `.99` and the exact bank match suggest yes, but the raw bytes are gone. The bank format spec is not in the repo.
- Other amount formats (currency symbols, leading `+`, parentheses for negatives, spaces inside numbers) would also be rejected. The log shows only the nine comma cases, but I did not check every format.
- Could the lost batch files be recovered from the mirror (`mirror-1..3` in the log) to verify the fix? Not checked.

## Where to look first

1. `lib/parse.awk:5` and `:14-15`: the whitespace strip, the rejecting regex, and the warning. The fix goes here.
2. `logs/ingest-2026-11-30.log:166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786`: the nine dropped rows and their expected values for a regression check.
3. `logs/ingest-2026-11-30.log:2768` and `:2770`: totals before the fix (`1463391.02`, `records=48266`). After the fix, total should be 1482913.27 if the 36 other drops contribute nothing.
4. `bin/ingest.sh:13`: parse warnings go to a log and do not fail the run. Optional change: fail the run (non-zero exit) when rows are dropped, so this is not silent next time. Not required for the fix.

## Not examined

- The log was not read line by line. The conclusions rest on grep over the whole file (`dropped`, `not a number`, `dedupe`, `sum total`, `done exit`) and on the lines quoted above. The 29 bad-date and 7 empty-id counts were counted by hand from grep output, not by a tool.
- `lib/clean.awk` and `lib/dedupe.awk` were read in full, and `README.md` in full. Git history was not examined beyond `HEAD` = `1d2a26a`.
- No fixture was run. I was not allowed to create files outside `findings.md`, and `sh bin/ingest.sh` needs a batch directory with `.csv` files, which I could not create in the repo or in `/tmp` under these constraints. The only test I ran was the awk regex check above, which I did with an inline program.
