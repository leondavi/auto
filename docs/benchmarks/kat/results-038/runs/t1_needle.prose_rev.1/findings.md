# Findings

**Summary:** The total is low because `lib/parse.awk` drops any row whose amount has a thousands separator (e.g. `1,204.50`). Nine such rows are in the log, and their amounts add up to exactly the reported gap (19522.25). The fix belongs in `lib/parse.awk`.

## Observations

1. Gap: 1482913.27 - 1463391.02 = 19522.25.
2. `lib/parse.awk:14` is the amount check, and it rejects comma-formatted amounts:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   `lib/parse.awk:15` logs the drop and `lib/parse.awk:16` skips the row:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
3. The log has exactly 9 "amount ... is not a number" warnings, listed below. Their sum is 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**, which equals the gap.
   - `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322`: `"2,310.00"`
   - `:611`: `"1,050.75"`
   - `:754`: `"3,999.99"`
   - `:1025`: `"1,120.00"`
   - `:1203`: `"1,486.20"`
   - `:1463`: `"5,000.00"`
   - `:1605`: `"1,333.33"`
   - `:1786`: `"2,017.48"`
4. The log has 45 `WARN  parse` lines in total. The other 36 are 28 `bad date ""` lines and 8 `empty id` lines. Those do not affect the gap if the amounts above explain it fully, but see the open questions.
   - Example, `logs/ingest-2026-11-30.log:15`: `2026-11-30T02:00:29Z WARN  parse   row=107 dropped: bad date ""`
   - Example, `logs/ingest-2026-11-30.log:216`: `2026-11-30T02:05:54Z WARN  parse   row=69 dropped: empty id`
5. The pipeline is `bin/ingest.sh:11-15`: `cat "$src"/*.csv | clean.awk | parse.awk 2>>"$log" | dedupe.awk 2>>"$log" | sum.awk > "$out/totals.txt"`.
   - `sum.awk` does `total += $3` and has no input validation.
   - The `;` field separator is fine for these rows, because the comma is inside the amount field.
6. Dropped rows only produce WARN lines. The script never fails and never reports the dropped count or dropped value in `totals.txt`, which is why this went unnoticed.
7. The row numbers in the log (`NR`) are line numbers after `clean.awk` has removed headers and blank lines, and they restart for each `parse.awk` run. In the log, `parse` appears to run once per batch (`INFO  parse   batch=0002 rows=150`), but `bin/ingest.sh:11` concatenates all CSVs into one stream. The log may therefore not come from this exact script version. I did not resolve this.

## Hypotheses

- **Cause (strongly supported by the exact arithmetic match):** the bank started sending amounts with thousands separators, and the strict numeric regex at `lib/parse.awk:14` rejects them.
- **Fix:** in `lib/parse.awk`, strip commas from `amount` before the regex check (e.g. `gsub(/,/, "", amount)` next to the existing trim at line 5). Keep emitting the cleaned value so `sum.awk` adds it correctly.
- **Test:** make a CSV with rows such as `TX-1;2026-11-30;Acme;1,204.50` and `TX-2;2026-11-30;Acme;10.00`. Run `sh bin/ingest.sh <dir> <outdir>`. Expect `total 1214.50`; before the fix the total is `10.00`.
- **Open point on the fix:** a value like `1,50` could be a European decimal comma. The fix should only accept the `1,234.56` grouping, i.e. `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$`. Anything else should still be rejected and logged.

## Open questions

- The `bad date ""` (28) and `empty id` (8) drops: are they legitimately malformed rows (junk or blank fields), or could they be real transactions with shifted fields? For example, a payee containing `;` would shift the columns, so `$4` would not be the amount. They cannot be checked because the batch files are gone. The amount drops alone explain the gap to the cent, so these are probably not contributing. Still, the next agent should consider whether to log the raw line for dropped rows.
- Row `row=64` shows up three times in the log (lines 480, 611 and 652) with different reasons. This is consistent with per-batch numbering, not a bug.
- I did not count the `dedupe` drops. Duplicate-id drops are intended behaviour per `README.md:8-10`. A same-id row with a different amount would be silently lost, but README says ids are unique across batches.

## Where to look first

- `lib/parse.awk:14`: the regex that rejects comma amounts. This is where the fix goes.
- `logs/ingest-2026-11-30.log`: search `is not a number` to confirm the nine rows.
- `bin/ingest.sh:13`: warnings go to `$INGEST_LOG`. Consider surfacing the dropped count.

## Not examined

- The remaining ~190 KB of DEBUG/INFO/ERROR log lines (cache evictions, fetch chunks). They look like noise unrelated to totals, and the arithmetic already closes the gap.
- Git history. There is one commit only (`28fc0fc`).
- I did not run the pipeline, because there is no sample data (batch files are deleted).
