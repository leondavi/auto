# Findings: 2026-11-30 ingest total is low by 19522.25

## Summary

The run's own `sum` line is `total=1463391.02`, which matches `out/totals.txt`. The gap to the bank (1482913.27 − 1463391.02 = 19522.25) is exactly the sum of nine transactions that `lib/parse.awk` rejected because their amounts contain a thousands separator (for example `"1,204.50"`). The cause is in `lib/parse.awk`, which does not accept commas in amounts. The fix belongs there, not in `dedupe.awk` or `sum.awk`.

## Observations

1. **Pipeline and the stage that drops rows.** `bin/ingest.sh` runs `clean.awk | parse.awk | dedupe.awk | sum.awk`. Parse and dedupe write their warnings to the log.
   - `bin/ingest.sh:12-15` (the pipeline):
     `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`

2. **The amount validation rejects commas.** `lib/parse.awk:8` strips only leading and trailing whitespace from the amount. `lib/parse.awk:17` then requires digits with an optional decimal part and no separators:
   - `lib/parse.awk:8`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   - `lib/parse.awk:17`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   - `lib/parse.awk:18`: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`

3. **The log shows the rejected amounts.** Nine "is not a number" drops happened in the main run (batches 0001–0260). Each is logged with its amount:
   - `logs/ingest-2026-11-30.log:166` `amount "1,204.50"`
   - `logs/ingest-2026-11-30.log:322` `amount "2,310.00"`
   - `logs/ingest-2026-11-30.log:611` `amount "1,050.75"`
   - `logs/ingest-2026-11-30.log:754` `amount "3,999.99"`
   - `logs/ingest-2026-11-30.log:1025` `amount "1,120.00"`
   - `logs/ingest-2026-11-30.log:1203` `amount "1,486.20"`
   - `logs/ingest-2026-11-30.log:1463` `amount "5,000.00"`
   - `logs/ingest-2026-11-30.log:1605` `amount "1,333.33"`
   - `logs/ingest-2026-11-30.log:1786` `amount "2,017.48"`

   Their sum is 19522.25, which equals the gap to the cent. Two more comma-amount drops appear in the 09:40 rerun (lines 2774 and 2778, amounts 5,000.00 and 2,017.48). The rerun reports "totals unchanged", so it did not touch `out/totals.txt`.

4. **The final totals.** These lines are the run's own summary:
   - `logs/ingest-2026-11-30.log:2768` `INFO  sum     total=1463391.02 records=48266`
   - `logs/ingest-2026-11-30.log:2770` `INFO  done    exit=0 rows_read=48685`

   48685 − 48266 = 419 rows dropped in total.

5. **Dedupe drops are large but plausibly correct.** `lib/dedupe.awk:5-8` drops any row whose id was already seen. The log has 374 `dropped: duplicate id` lines (for example `logs/ingest-2026-11-30.log:16`). The README says these are bank mirror re-sends and that ids are unique across batches. The comma-amount explanation accounts for the whole gap without any dedupe loss, so dedupe does not appear to be the cause. Note that the dedupe drops are not verified against the bank.

6. **Other parse drops are not explained by the log.** The log also shows about 36 `bad date ""` drops and about 8 `empty id` drops (for example `logs/ingest-2026-11-30.log:15`, `logs/ingest-2026-11-30.log:216`). The log does not print their amounts, so their value is unknown. They do not contribute to the gap, since the nine comma rows explain it to the cent.

7. **Unrelated noise.** The log also has `ERROR cache stale entry evicted` lines, `upload archive returned HTTP 503` retries, and one `mirror timeout` (line 2762). None of them are reflected in the arithmetic.

## Hypotheses

- **Primary (strongly supported):** `lib/parse.awk` rejects amounts with thousands separators (`1,204.50`). The fix should remove commas before validation, for example `gsub(/,/, "", amount)` after line 8. Commas should be stripped only from the amount field, not from the whole line, since the file is semicolon-separated. Validation would then accept `1204.50`.
- **Test:** rerun the pipeline on a small batch containing `TX;2026-11-30;Payee;1,204.50` and expect the row to be counted. Also check that `1.204,50` style amounts, if they exist, are not silently accepted.
- **Secondary (not examined):** the commit `172164c` ("parse.awk: header comment; drop rows with an empty payee") touched this same file. It is possible it changed the amount handling. The log cannot show that, and the git history call was refused (see Not examined).

## Open questions

- Did any amount-related code exist before commit `172164c`, and was a comma-stripping line removed in that commit? I could not check.
- What are the "bad date" and "empty id" rows? Their raw lines are not in the log, and the batch files are deleted. If they are malformed rows and not a separate bug, they should be checked.
- Are any amounts in the batches formatted in other ways (for example `1.204,50`, a currency symbol, or a leading `+`)? The log shows only the ones it rejected.
- Are the 374 duplicate drops really mirror re-sends? That cannot be checked from the log (it only shows ids).
- The 09:40 rerun reports "totals unchanged". That is consistent with `out/totals.txt` not being rewritten, but I did not check that directly.

## Where to look first

1. `lib/parse.awk`: lines 8 and 17 (amount cleaning and validation). This is where the fix belongs.
2. `logs/ingest-2026-11-30.log`: lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786 (the nine main-run comma rejections), and line 2768 (the total).
3. `lib/dedupe.awk`: lines 4–8. Checked, and ruled out as the cause of the gap.
4. `README.md`: lines 7–12. Describes the expected input format and the dedupe rule.

## Not examined

- **Git history.** I tried `git log -p -- lib/parse.awk` and the command was refused as needing approval. I did not work around it. The next agent can run `git show 172164c -- lib/parse.awk` to check whether comma handling existed before that commit.
- **Batch files.** They were deleted after the run, so I could not inspect the raw rows.
- **Test run.** I did not run the pipeline, because the only commands allowed were `sh bin/*`, `sh lib/*`, `sh repro.sh*`, and `awk *`, and I did not try to run them against the log. The arithmetic was checked by hand.
- **`lib/clean.awk` and `lib/sum.awk`.** Read in full, and they do not affect amounts. `clean.awk` only strips CR, headers and blank lines. `sum.awk` adds `$3` with no validation.
