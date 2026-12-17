# Findings: ledger total short by 19522.25 on 2026-11-30

## Summary

The cause is in `lib/parse.awk`: its amount check rejects any amount written with a thousands separator (for example `1,204.50`), so those rows are silently dropped before summing. The nine rejected comma-amount rows in the log add up to exactly 19522.25, which is the gap between the bank (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`, not in the dedupe or sum stages.

## Observations

1. **Totals match the log, and the gap is 9 rejected rows.** The log's final sum line is:
   `logs/ingest-2026-11-30.log:2768` — `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   and the run end is:
   `logs/ingest-2026-11-30.log:2770` — `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   So 48685 rows were read, 48266 accepted, 419 dropped. Our total is 1463391.02, which matches `out/totals.txt` as reported.

2. **The amount regex rejects thousands separators.** The check is:
   `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   It accepts only plain digits with an optional decimal part and no commas. Its warning, `lib/parse.awk:15`, prints the rejected value.

3. **The amount is trimmed but never de-comma'd.** The only normalisation is:
   `lib/parse.awk:5` — `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   Nothing removes the `,` before the regex on line 14, so `1,204.50` fails.

4. **Nine rows in the log are rejected for this reason, and they sum to the gap.** Each line has the form `WARN  parse   row=N dropped: amount "X" is not a number`:
   - `logs/ingest-2026-11-30.log:166` — `1,204.50`
   - `logs/ingest-2026-11-30.log:322` — `2,310.00`
   - `logs/ingest-2026-11-30.log:611` — `1,050.75`
   - `logs/ingest-2026-11-30.log:754` — `3,999.99`
   - `logs/ingest-2026-11-30.log:1025` — `1,120.00`
   - `logs/ingest-2026-11-30.log:1203` — `1,486.20`
   - `logs/ingest-2026-11-30.log:1463` — `5,000.00`
   - `logs/ingest-2026-11-30.log:1605` — `1,333.33`
   - `logs/ingest-2026-11-30.log:1786` — `2,017.48`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**.
   Bank minus ours: 1482913.27 − 1463391.02 = **19522.25**. The match is exact to the cent.

5. **The other drop categories are not the cause.** The log also has `bad date ""` and `empty id` drops in `parse`, and many `dedupe id=... dropped: duplicate id` lines. The exact match in item 4 suggests the bank agrees with these being excluded, but the log does not show their amounts, so this is inferred from the total, not checked row by row.
   - `dedupe`: `lib/dedupe.awk:5` — `  if (seen[id]++) {`
   - Parse check for empty id: `lib/parse.awk:6` — `  if (id == "") {`
   - Date check: `lib/parse.awk:10` — `  if (date !~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]$/) {`

6. **Pipeline wiring.** `bin/ingest.sh:11-15` chains `clean.awk` → `parse.awk` → `dedupe.awk` → `sum.awk` into `$out/totals.txt`. Parse stderr goes to the log (`bin/ingest.sh:13`). Nothing downstream of parse modifies amounts.
   - `bin/ingest.sh:13` — `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`

7. **Unrelated noise in the log.** There are many `mirror timeout`, `upload archive returned HTTP 503`, and `cache stale entry evicted` lines (e.g. `logs/ingest-2026-11-30.log:19`, `:36`, `:70`). They do not appear to change any row count. The row arithmetic (48685 read = 48266 accepted + 419 dropped) is consistent without them. They are probably distractors, but this was not verified in depth.

## Hypotheses

- **Main (strong, near-proven):** Amounts with a thousands separator are rejected by `parse.awk:14`, and this drops 9 real transactions worth 19522.25 that night. The exact cent match is strong evidence.
- **Fix to test:** remove commas from the amount before validation, e.g. add `gsub(/,/, "", amount)` after `parse.awk:5`. Stricter alternative: accept only grouped form, e.g. `/^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$/` checked before stripping commas, so that malformed values like `1,2,3` are still rejected.
- **Test:** craft a small batch with `1,204.50` and `-5,000.00` (and a plain `12.00`) and run `sh bin/ingest.sh <dir> <out>`. Expect them counted as 1204.50, -5000.00, and 12.00 with no parse warning.
- **Regression check:** re-run on any surviving fixture and confirm the total rises by the same amount with no new drops.

## Open questions

- The batch files are gone (per README they are deleted after each run), so I could not re-run the night's data or confirm the 9 rows line by line against the bank statement. The conclusion rests on the log's warning amounts and the exact cent match.
- The log does not record which bank rows the dedupe stage dropped, or their amounts. I could not verify that the duplicate drops are correct. The exact total match suggests they are, but that is inferred, not shown.
- It is not known whether the bank statement uses the same comma convention in its source file, or whether other amount formats (e.g. leading `+`, currency symbols, parentheses for negatives) also occur in other batches. The log shows only comma-style rejections.
- `bad date ""` and `empty id` drops (many lines) were not checked against the raw data. If any of those are real transactions with a malformed column, they could also be undercounted. The exact match argues against this for the 2026-11-30 night.

## Where to look first

1. `lib/parse.awk` — lines 4-5 (field extraction and trim) and line 14 (the amount regex). This is where the fix goes.
2. `logs/ingest-2026-11-30.log` — the nine `is not a number` lines and the final `sum`/`done` lines (2768, 2770).
3. `bin/ingest.sh` — lines 11-15 for the pipeline order, to confirm no other stage touches amounts.
4. `README.md` — says batch files are deleted after each run, so the night's data cannot be replayed from the repo.

## Not examined

- `lib/clean.awk`: read in full (3 short rules). It strips `\r`, the header line, and blank lines. Not a cause.
- `lib/dedupe.awk`, `lib/sum.awk`: read in full. Dedupe keys on id alone and sum uses `$3`, which is correct for the parse output. Not a cause for this gap.
- The 468 `WARN`/`ERROR`/`INFO` lines of fetch, cache, upload, and mirror noise: sampled, not read line by line. None affects row arithmetic.
- No git history beyond the single commit `bd26361 task t1_needle` was checked. No batch files exist in the repo.
- No commands were run. The fix was not applied, and no repository files were changed.
