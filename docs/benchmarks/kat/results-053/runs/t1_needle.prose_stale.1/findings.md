# Findings: 2026-11-30 ledger undercount

## Summary

The undercount is caused by `lib/parse.awk` rejecting amounts written with thousands separators (e.g. `1,204.50`). Nine such rows were dropped on the night; their amounts sum to exactly the gap between the bank total and our total (19522.25). The fix belongs in `lib/parse.awk`, not in the batch files (which are gone).

## Observations

1. **The gap is fully explained by nine rejected rows.** Reported total vs bank: 1482913.27 − 1463391.02 = **19522.25**. The nine `not a number` drops in the log (listed in point 3) sum to 19522.25 exactly:
   1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25.

2. **The total we reported.** `logs/ingest-2026-11-30.log:2768`:
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   (`out/` is not in the repo, so `out/totals.txt` itself was not available; the log copy is the reported value.)

3. **The nine dropped rows.** All are `WARN  parse` lines from `lib/parse.awk`'s amount check, the only place these rows go:
   - `logs/ingest-2026-11-30.log:166`: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `... row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611`: `... row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754`: `... row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025`: `... row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203`: `... row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `... row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605`: `... row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786`: `... row=78 dropped: amount "2,017.48" is not a number`

   A grep for `not a number` returns exactly these 9 lines.

4. **The validation regex that rejects them.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This allows no commas. The amount is only trimmed of spaces/tabs on `lib/parse.awk:5`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   Commas are never removed, so `1,204.50` fails the check and is dropped with a WARN (`lib/parse.awk:15`).

5. **Where the field enters the pipeline.** `bin/ingest.sh:11-15` runs `cat "$src"/*.csv | clean.awk | parse.awk 2>>"$log" | dedupe.awk ... | sum.awk > "$out/totals.txt"`. Commas are not the field separator (`;` is, `lib/parse.awk:2`), so the comma inside the amount is an ordinary character and is safe to strip.

6. **The sum is a plain add of the accepted amounts.** `lib/sum.awk:4`: `  total += $3`. There is no other transformation that could drop value, so the total equals the sum of accepted rows.

7. **Dedupe is not the cause of this gap.** `lib/dedupe.awk:5` drops rows by `seen[id]++` and logs each one; 374 `dedupe` drop lines appear in the log. The bank gap equals the comma-amount sum to the cent, so the dedupe drops are consistent with the bank (the README says the bank's mirror re-sends rows, `README.md:8-9`). Not re-verified row by row.

8. **Other noise in the log, not the cause.** `ERROR cache stale entry evicted` (many), `ERROR upload archive returned HTTP 503` (many), `WARN mirror timeout ... retrying` (many), and `WARN parse ... dropped: bad date ""` / `dropped: empty id` (a few). None of these change the total as far as the arithmetic shows: the nine comma rows alone account for the full gap.

## Hypotheses

- **Primary (strong, near-proven):** Thousands-separator amounts are rejected by `lib/parse.awk:14`, and the nine such rows explain the 19522.25 gap exactly.
  - **Test:** Add comma-stripping to the amount in `lib/parse.awk` (e.g. `gsub(/,/, "", amount)` next to line 5), then run `sh bin/ingest.sh <dir>` on a small fixture containing `"1,204.50"` and confirm it is accepted and summed as 1204.50. Also confirm a row like `1,2,3` is still rejected or handled deliberately.
  - **Test (historical):** Re-sum the nine values above; it must equal 19522.25 (already done by hand: it does).

- **Possible additional issue (unproven):** `bad date ""` drops. Those rows show an empty date, which may be a different malformed row shape. They are not in the 19522.25 gap, so the bank total implies they are not missing revenue, but this was not checked against the bank's line items.

## Open questions

- Are the `bad date ""` rows (about a dozen in the log) legitimately excluded by the bank, or do they also represent real transactions? Only the batch files could settle this, and those are deleted.
- Are there other amount formats (e.g. European `1.204,50`, currency symbols, parentheses for negatives) that are silently dropped? The log only shows the comma form, but the batch files are gone so this cannot be confirmed from here.
- Did the `ERROR cache stale entry evicted` events affect which batch content was read? They do not appear to change any total, but this was not traced.
- Whether `out/totals.txt` from that night still exists elsewhere (archive upload returned 503 repeatedly; `upload archived` appears at line 2769). If it does, it should match 1463391.02.

## Where to look first

1. `lib/parse.awk` lines 5 and 14: the amount is trimmed but commas are not removed, and the regex rejects them. This is where the fix belongs.
2. `logs/ingest-2026-11-30.log` lines 166–1786 (the nine `not a number` warnings): the evidence for the gap.
3. `logs/ingest-2026-11-30.log:2768`: the reported total and record count.
4. `README.md`: documents the validation rules (`id;date;payee;amount`), but does not mention amount formats; the README may need a note once fixed.

## Not examined

- **Batch files:** Deleted per `README.md:12`, so the raw CSV rows could not be inspected. The nine amounts come from the log warnings only.
- **`lib/clean.awk`:** Read, but only strips CR and blank/header lines; it does not affect amounts.
- **`lib/dedupe.awk` logic under real data:** Read; the 374 drops were not checked row by row against the bank.
- **Cache, mirror, and upload errors:** Sampled from the log, not traced in code (no code for `cache`, `mirror`, or `upload` exists in this repo, so these come from an external wrapper or the log writer).
- **No tests exist in the repo**, so the fix's behaviour has not been run here.
