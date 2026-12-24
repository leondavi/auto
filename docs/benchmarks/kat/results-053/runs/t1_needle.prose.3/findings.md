# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary

The shortfall is fully explained by amounts written with a thousands separator (e.g. `1,204.50`). `lib/parse.awk` rejects any amount containing a comma, so those 9 rows are dropped before they reach the sum. The 9 dropped amounts add up to exactly 19522.25, which is the gap between the bank (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`, where amounts are normalised and validated.

## Observations

1. **Totals and row accounting (log end).** The run completed with `exit=0`, but the total is short:
   - `logs/ingest-2026-11-30.log:2768`: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   - `logs/ingest-2026-11-30.log:2770`: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   - 48685 read − 48266 counted = 419 dropped. This equals 374 dedupe WARNs + 45 parse WARNs.

2. **Parse validation rejects comma amounts.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This regex allows only digits, an optional minus and an optional decimal part. It has no comma allowance. The rejection is reported at `lib/parse.awk:15`:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`

3. **The 9 comma rows (the only "is not a number" drops).** Every such WARN in the log is a comma amount:
   - `logs/ingest-2026-11-30.log:166`: `row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611`: `row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754`: `row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025`: `row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203`: `row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605`: `row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786`: `row=78 dropped: amount "2,017.48" is not a number`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**.
   Check: 1463391.02 + 19522.25 = 1482913.27, which is exactly the bank figure.

4. **Amount normalisation strips only whitespace.** `lib/parse.awk:5`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   Nothing removes commas, so `1,204.50` reaches the regex on line 14 unchanged.

5. **The pipeline itself.** `bin/ingest.sh:11-15` runs `cat "$src"/*.csv | clean.awk | parse.awk | dedupe.awk | sum.awk > "$out/totals.txt"`. Parse WARNs go to `$log` via `2>>"$log"` at `bin/ingest.sh:13`. `log` defaults to `/dev/stderr`, and `INGEST_LOG` sets it. The summing is correct: `lib/sum.awk:4` is `  total += $3`, which is fine for plain decimals.

6. **Dedupe drops appear to be correct.** `lib/dedupe.awk:5` is `  if (seen[id]++) {`. It drops 374 rows by id. Because the comma rows alone explain the gap to the cent, these drops are not contributing to the discrepancy. This is consistent with the README (`README.md:7-10`) saying the mirror re-sends rows and ids are unique.

7. **Other parse drops (not part of the gap).** The log also has 36 WARNs of `bad date ""` or `empty id` (e.g. `logs/ingest-2026-11-30.log:15`, `:216`). The bank total reconciles without them, so they are most likely genuine junk rows. This was not checked in detail.

8. **Noise in the log.** There are `ERROR cache   stale entry evicted` lines (e.g. `logs/ingest-2026-11-30.log:19`) and `ERROR upload  archive returned HTTP 503` (`logs/ingest-2026-11-30.log:70`). Neither affects the sum, since the exact reconciliation above leaves no room for them.

## Hypotheses

- **H1 (strong, consistent with all evidence):** The shortfall is caused by thousands-separated amounts being rejected in `lib/parse.awk:14`. The 9 rows sum to exactly the gap.
- **How to test:** Run the fixed pipeline on a synthetic batch containing `1,204.50` and confirm the sum rises by 1204.50. If a fixed copy is available, rerun against the log's row set, or confirm that the parse WARN count for "is not a number" drops from 9 to 0.
- **Suggested fix:** normalise the amount before validation, for example by removing commas in `lib/parse.awk:5` (e.g. `gsub(/,/, "", amount)`). Keep the regex on line 14 as it is. Consider also whether negative or parenthesised forms need handling. None appear in the log.

## Open questions

- Are commas always thousands separators, and never decimal commas (`1204,50`)? The log only shows dot-decimal forms, so the fix should assume dot decimals.
- The raw batch files were deleted, so the original rows cannot be re-checked. The reconciliation relies only on the log's WARN lines.
- Whether the 36 `bad date` / `empty id` rows are genuine junk or a second, unrelated format problem. The exact reconciliation suggests the bank excludes them too, but this was not verified.
- The dedupe is by id only. The log does not show whether any duplicate id carried a different amount. The exact match suggests not, but it was not checked.

## Where to look first

- `lib/parse.awk:5` and `lib/parse.awk:14-15`: the amount normalisation and validation. This is where the fix belongs.
- `logs/ingest-2026-11-30.log:166-1786` (the 9 "is not a number" lines): the proof of the cause.
- `logs/ingest-2026-11-30.log:2768-2770`: the final totals and row counts.
- `bin/ingest.sh:11-15`: the pipeline order, to confirm that parse runs before sum and that clean.awk does not touch amounts.

## Not examined

- `lib/clean.awk`: read in full (6 lines). It only strips CR, the header and blank lines, so it is not the cause.
- The rest of the log (about 2,770 lines): searched by pattern (WARN, totals, "is not a number", the summary). Per-batch fetch, cache and chunk lines were not read individually, since they do not change the arithmetic.
- The `out/` directory and the previous `totals.txt`: not present in the repo.
- Git history: only one commit (`1c2493c task t1_needle`), so there is no earlier version to compare.
- No repository files were changed. The only file created is this `findings.md`.
