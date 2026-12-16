# Findings: 2026-11-30 ingest undercount

## Summary

The run total was 1463391.02 and the bank says 1482913.27, a difference of 19522.25. The log accounts for that difference exactly: nine rows with thousands-separated amounts (for example `"1,204.50"`) were rejected by `lib/parse.awk` as "not a number". The rejection rule is at `lib/parse.awk:17`, and nothing upstream strips the commas. No code was changed.

## Observations

1. **Root cause, confirmed by arithmetic.** `lib/parse.awk:17`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This regex has no allowance for `,` thousands separators. The amount is only trimmed of surrounding spaces and tabs (`lib/parse.awk:8`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`). Nothing strips commas before this check.

2. **The nine rejected amounts sum to exactly the missing total.** Main run, `logs/ingest-2026-11-30.log`, 02:00–03:11 UTC:
   - line 166: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number` (1204.50)
   - line 322: `row=40 ... "2,310.00"` (2310.00)
   - line 611: `row=64 ... "1,050.75"` (1050.75)
   - line 754: `row=80 ... "3,999.99"` (3999.99)
   - line 1025: `row=92 ... "1,120.00"` (1120.00)
   - line 1203: `row=101 ... "1,486.20"` (1486.20)
   - line 1463: `row=104 ... "5,000.00"` (5000.00)
   - line 1605: `row=55 ... "1,333.33"` (1333.33)
   - line 1786: `row=78 ... "2,017.48"` (2017.48)

   Sum = 19522.25 = 1482913.27 − 1463391.02.

3. **Row counts reconcile.** Log line 2770: `INFO  done    exit=0 rows_read=48685`. Line 2768: `INFO  sum     total=1463391.02 records=48266`. The difference is 419 rows. That splits as 374 `dropped: duplicate id` WARN lines (dedupe), 9 `not a number` amount drops, and 36 `bad date ""` / `empty id` drops in parse. The 36 are not expected to carry value, but they have not been verified against the batch data, which is gone. The 374 dedupe drops are the mirror re-sends the README describes, and the arithmetic shows they are not the cause of the gap.

4. **The 09:40 rerun repeats the bug and does not fix it.** Log lines 2771–2780:
   - `2026-11-30T09:40:01Z INFO  rerun   requested by ops: batches 0137 0169`
   - line 2774: `WARN  parse   row=88 dropped: amount "5,000.00" is not a number`
   - line 2778: `WARN  parse   row=41 dropped: amount "2,017.48" is not a number`
   - line 2780: `2026-11-30T09:40:08Z INFO  rerun   done: totals unchanged`

   "totals unchanged" is logged even though the two rejected rows were dropped again. No `sum` line follows, so the rerun does not appear to recompute or write `out/totals.txt`. This line is misleading and should not be read as evidence the total is correct.

5. **Log does not record the rejected transaction ids.** The "not a number" WARN lines carry `row=` and the raw amount, but no `id=` or `payee=`. Recovering the affected transaction ids from the log alone is not possible. The row numbers are cumulative across the concatenated stream (`NR` in parse.awk), not per-batch, so they cannot be mapped back to a batch file without the input.

6. **Pipeline shape.** `bin/ingest.sh:11-15`:
   ```
   cat "$src"/*.csv \
     | awk -f "$here/lib/clean.awk" \
     | awk -f "$here/lib/parse.awk" 2>>"$log" \
     | awk -f "$here/lib/dedupe.awk" 2>>"$log" \
     | awk -f "$here/lib/sum.awk" > "$out/totals.txt"
   ```
   `clean.awk` only strips CR, header and blank lines. It does not touch amounts. `sum.awk` (`total += $3`) adds the amount field as-is, so it would be correct only if parse had already normalised commas out.

## Hypotheses

- **H1 (strong, consistent with the numbers):** Amounts containing `,` thousands separators are rejected in `parse.awk` line 17. Fix: strip commas from `amount` before the regex, e.g. add `gsub(/,/, "", amount)` next to the existing trim at line 8. Alternative placement: `clean.awk`, which is the stage meant for normalising input. Either placement is plausible; the choice is for the fix agent.
- **Test:** Feed a one-row stream such as `TX-1;2026-11-30;ACME;1,204.50` through `sh bin/ingest.sh <dir> <outdir>` (or through `awk -f lib/clean.awk | awk -f lib/parse.awk`) before and after the change. Before the change the row should appear as a WARN and not in output. After the change it should appear as `TX-1 2026-11-30 1204.50`. Also test `"-1,000.00"` and `"1,234,567.89"`.
- **H2 (weak, ruled out for this night):** Dedupe over-drops. The 374 duplicates reconcile with the gap exactly once the nine amounts are counted, so this is not the cause for 2026-11-30. It could still be wrong in general if two genuinely distinct transactions share an id. The README says ids are unique across batches, so this is low priority.

## Open questions

- Whether the bank's 1482913.27 includes the 36 bad-date / empty-id rows. The log shows those rows only by row number and no amount, so they cannot be checked. The 9 amount rows are the only drops whose value appears in the log, and they account for the whole gap, which suggests the 36 contribute nothing or are already excluded by the bank.
- Whether thousands-separated amounts occur on other nights. Only this one night's log is available. Its 9 comma-amount rows out of 48685 are the only ones seen here.
- Whether any other stage (for example the upstream `fetch` / mirror step) reformats amounts. Not visible in the log.
- Whether the rerun at 09:40 is meant to rewrite `out/totals.txt`. The code in `bin/ingest.sh` writes `out/totals.txt` on every run, but the log's rerun line does not show a `sum` or `upload` step. Unclear how the rerun is invoked; `bin/ingest.sh` has no rerun logic.

## Where to look first

1. `lib/parse.awk:8` and `lib/parse.awk:17`. The amount normalisation and the numeric check. This is the cause.
2. `lib/clean.awk`. The other candidate location for the normalisation, since it is the stage that cleans input.
3. `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786 (main-run amount rejects), and lines 2770 and 2780 (summary and misleading rerun message).
4. `README.md` lines 7–10 and 12. The documented behaviour (cleaning, dedupe, `out/totals.txt`, batch files deleted after each run). Note README does not describe amount format.

## Not examined

- `git` history. Shell `git` commands were not in the allowed list for this run. The last two commits are `6238b95 parse.awk: header comment; drop rows with an empty payee` and `2be40e3 task t1_needle`. It is not known whether the amount regex changed recently. `.git/logs/HEAD` could be read with the file tool to check.
- The remaining log lines (about 2,700 of 2,781). I searched for WARN, INFO summary, amount-reject, dedupe and parse-drop patterns, and read the summary region at 2750–2781. I did not read every DEBUG line (fetch chunks, gc, cache), which are unlikely to affect the total.
- `out/` directory. It does not exist in the repo, so the output of the bad run could not be inspected.
- Batch files. They are deleted after each run, as the README says, so the raw input cannot be checked.
