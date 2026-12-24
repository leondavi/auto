# Findings: 2026-11-30 ledger undercount

## Summary

The run lost exactly 19522.25 (1482913.27 − 1463391.02) because `lib/parse.awk` rejects amounts written with thousands separators such as `"1,204.50"`. Nine such rows were dropped, and their amounts sum to exactly 19522.25. The fix belongs in `lib/parse.awk`: strip commas from the amount before the numeric check.

## Observations

1. **The validator rejects comma amounts.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This accepts only plain digits with an optional decimal part, so `1,204.50` fails. The same file only trims whitespace from the amount (`lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`), and nothing removes commas.

2. **Nine rows were dropped for comma amounts.** `logs/ingest-2026-11-30.log`, all `WARN parse`:
   - line 166: `row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `row=40 dropped: amount "2,310.00" is not a number`
   - line 611: `row=64 dropped: amount "1,050.75" is not a number`
   - line 754: `row=80 dropped: amount "3,999.99" is not a number`
   - line 1025: `row=92 dropped: amount "1,120.00" is not a number`
   - line 1203: `row=101 dropped: amount "1,486.20" is not a number`
   - line 1463: `row=104 dropped: amount "5,000.00" is not a number`
   - line 1605: `row=55 dropped: amount "1,333.33" is not a number`
   - line 1786: `row=78 dropped: amount "2,017.48" is not a number`

   Their sum is 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**. That equals the reported gap exactly.

3. **The run total and record count.** `logs/ingest-2026-11-30.log:2768`:
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   This matches `out/totals.txt` as reported. The progress line at `logs/ingest-2026-11-30.log:2767` shows `260/260 batches, 48266 rows accepted so far`, so all 260 batches were processed.

4. **The sum step is not at fault.** `lib/sum.awk:4` is `  total += $3` and `lib/sum.awk:8` prints `printf "total %.2f\n", total`. It adds whatever the upstream stages pass, so it is consistent with the log.

5. **Dedupe removes 374 rows, and they do not appear to carry the gap.** `lib/dedupe.awk:5` is `  if (seen[id]++) {`, and it is global across the whole concatenated stream (`bin/ingest.sh:11-14`). The log has 374 `dedupe ... dropped: duplicate id` lines. Because the parse-drop sum matches the gap exactly, the duplicate drops are most likely true mirror re-sends and not lost money. This is an inference, not proven (see Open questions).

6. **Parse also drops rows for empty dates and empty ids.** `lib/parse.awk:6` (`if (id == "")`) and `lib/parse.awk:10` (`if (date !~ ...)`) drop 36 rows (`grep` for `bad date|empty id`). Their amounts are not logged, so they cannot be checked. Examples: `logs/ingest-2026-11-30.log:15` `row=107 dropped: bad date ""`, `logs/ingest-2026-11-30.log:216` `row=69 dropped: empty id`.

7. **The pipeline itself.** `bin/ingest.sh:11-15`:
   ```
   cat "$src"/*.csv \
     | awk -f "$here/lib/clean.awk" \
     | awk -f "$here/lib/parse.awk" 2>>"$log" \
     | awk -f "$here/lib/dedupe.awk" 2>>"$log" \
     | awk -f "$here/lib/sum.awk" > "$out/totals.txt"
   ```
   `set -eu` is on (`bin/ingest.sh:4`), but a pipeline's exit status is that of the last command, so an upstream failure would not be caught.

8. **Unrelated log noise.** There are many `ERROR upload archive returned HTTP 503` lines, `ERROR cache stale entry evicted` lines, and `WARN mirror timeout` lines. The run still finished and produced a total. They do not explain the gap, but this has not been checked in depth.

## Hypotheses

- **H1 (most likely, strongly supported): comma thousands separators.** The fix is to remove commas from the amount in `lib/parse.awk` before the numeric regex. Plausible one-line change: `gsub(/,/, "", amount)` next to the existing trim on line 5, or in `lib/clean.awk` if you prefer cleaning there. Test by feeding a row such as `TX-1;2026-11-30;Payee;1,204.50` through the four stages and checking that the total includes 1204.50.
- **H2 (not supported by the sum):** duplicate ids dropped by `dedupe.awk` are real transactions. The exact match with H1 argues against this, but it cannot be ruled out without batch files.
- **H3:** the 36 empty-date or empty-id rows hold money. The gap is already fully explained by H1, so this is unlikely unless the bank figure also includes them. Testing needs the batch files, which the README says are deleted after each run.

## Open questions

- Whether the 36 rows dropped for empty date or empty id carry amounts (not logged; the batch files are gone).
- Whether the 374 duplicate-id drops are all identical mirror re-sends. The log does not show amounts or payloads. The README claims ids are unique across batches, which the 374 drops appear to contradict or at least strain.
- Whether any amounts in other formats (for example negative with a comma, or a currency symbol) are also dropped. The log only shows the nine comma cases, and the sum matches them exactly, so none of those formats appear in this night's data.
- The cache "stale entry evicted" errors: whether they can cause a batch to be read stale. Not examined.

## Where to look first

1. `lib/parse.awk:4-5, 14`: amount extraction, trimming, and the numeric check. This is where the fix goes.
2. `logs/ingest-2026-11-30.log:166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786`: the nine dropped comma rows.
3. `logs/ingest-2026-11-30.log:2768`: the reported total and record count, to confirm against the bank figure after the fix.
4. `lib/clean.awk:2-5`: an alternative place for normalisation, if you want all cleaning in one stage. Not required.
5. `README.md:7-10`: the documented format (`id;date;payee;amount`) and the assumption that ids are unique across batches.

## Not examined

- The batch files. The README says they are deleted after each run, so the rows that were dropped cannot be read directly.
- The `cache`, `mirror`, `upload`, and `gc` log entries beyond counting them. They are not on the total's code path as far as I can tell.
- No repository file was modified, and no tests were run. I could not execute the pipeline (the shell commands were restricted in this run), so the fix described above is verified only by reading the code and by the arithmetic against the log.
