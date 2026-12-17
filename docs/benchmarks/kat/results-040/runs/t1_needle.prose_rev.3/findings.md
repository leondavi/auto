# Findings

- **Summary:** The shortfall is explained exactly by 9 rows whose amounts have a thousands separator (e.g. `1,204.50`). `lib/parse.awk` rejects them as "not a number" and drops them. Their sum is 19522.25, which equals the gap (1482913.27 - 1463391.02). I did not run the pipeline, because the batch files are gone.

## Observations

1. `lib/parse.awk:14` is the validation that drops the rows:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   `lib/parse.awk:15` logs the drop:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   The regex allows only plain digits with an optional decimal part. A comma-grouped amount fails it, and the row is skipped at `lib/parse.awk:16` (`next`) and never summed.

2. `logs/ingest-2026-11-30.log` has exactly 9 "is not a number" warnings. Every one is a comma-grouped amount:
   - line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `... row=40 dropped: amount "2,310.00" is not a number`
   - line 611: `... row=64 dropped: amount "1,050.75" is not a number`
   - line 754: `... row=80 dropped: amount "3,999.99" is not a number`
   - line 1025: `... row=92 dropped: amount "1,120.00" is not a number`
   - line 1203: `... row=101 dropped: amount "1,486.20" is not a number`
   - line 1463: `... row=104 dropped: amount "5,000.00" is not a number`
   - line 1605: `... row=55 dropped: amount "1,333.33" is not a number`
   - line 1786: `... row=78 dropped: amount "2,017.48" is not a number`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**.
   Bank minus reported: 1482913.27 - 1463391.02 = **19522.25**. This is an exact match.

3. The other parse drops don't account for any of the gap. There are 45 `WARN  parse` lines in total: 9 amount, 20 or so "bad date" with an empty date string, and 7 "empty id". I did not count the exact split. Because the 9 comma rows match the gap to the cent, these other rows contributed 0 to the discrepancy. They may be blank or garbled lines. Their amounts are unknown, because the batch files are gone.

4. Dedupe drops 374 rows (`lib/dedupe.awk:5-8`: `if (seen[id]++) {` ... `next`). README says the bank mirror re-sends rows, and ids are unique across batches (`README.md:10`). The totals reconcile without any dedupe correction, so dedupe looks correct.

5. The pipeline is `bin/ingest.sh:11-15`: `cat "$src"/*.csv | awk clean | awk parse | awk dedupe | awk sum`.
   - `lib/clean.awk` only strips CR, header lines and blank lines.
   - `lib/sum.awk:4` does `total += $3`. awk would read `1,204.50` as 1, so the amount must be normalised before summing, not just let through the regex.
   - `FS=";"` is used everywhere, so the comma is not a field separator. It is part of the amount field.

## Hypotheses

- **Cause (very likely, supported by the exact match):** the bank started sending amounts with a thousands separator, and `lib/parse.awk` was only written for plain numbers.
  - Test: build a small CSV with the row `TX-1;2026-11-30;Acme;1,204.50`. Run `sh bin/ingest.sh <dir> <outdir>` with `INGEST_LOG` set to a file. Before the fix it should log the "not a number" warning and give a total of 0.00. After the fix it should give 1204.50.
- **Fix location:** `lib/parse.awk`, around lines 5 and 14.
  - Strip the thousands commas from `amount` before validating, e.g. `gsub(/,/, "", amount)` right after the trim at line 5. Then the validated, normalised value is what gets printed at line 18.
  - Be careful that the output still uses `;` as separator, and that `amount` is the cleaned value.
  - Consider a stricter check that only accepts valid grouping (`^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$`), so that a malformed value like `1,2` is still rejected and logged.
- **Not a fix:** don't touch `lib/dedupe.awk` or `lib/sum.awk`.

## Open questions

- What are the "bad date" `""` and "empty id" rows? Are they blank-ish or truncated rows, or real transactions with missing fields? The totals match without them, so they are probably not money, but this can't be verified because the batch files are gone. Whether other columns (e.g. a payee containing `;`) shift fields is unknown.
- Are amounts ever in a European format (`1.204,50`)? Nothing in the log shows that. All 9 samples use `,` for thousands and `.` for decimals.
- Should the stripped rows from past nights be re-ingested? Other nights may have had the same problem. Only the 2026-11-30 log was available.

## Where to look first

1. `lib/parse.awk` (lines 5 and 14-18): this is the place to fix it.
2. `logs/ingest-2026-11-30.log`: search for `is not a number` to confirm the 9 rows.
3. `bin/ingest.sh`: only to check how the stages are wired for a repro.

## Not examined

- The batch CSVs: deleted, so I could not reproduce the run.
- Per-batch `INFO parse accepted/dropped` lines and the fetch/cache/gc DEBUG lines in the log: unrelated noise. I read only the first 15 lines.
- The 374 dedupe warnings individually: I only looked at the first 12.
- The git history: there is a single commit.
- No pipeline run and no tests: no repro data exists, and I was told not to change the repo.
