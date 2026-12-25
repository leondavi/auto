# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary

The run dropped nine rows whose amounts had thousands separators (e.g. `1,204.50`). `lib/parse.awk` rejects any amount that is not plain digits with an optional dot, so those rows were silently excluded from the total. The nine dropped amounts sum to exactly 19522.25, which equals the gap between the bank (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`, where the amount is cleaned and validated. Nothing has been changed in the repo.

## Observations

1. **The nine dropped rows account for the whole gap.** Log lines (warnings written by `parse.awk`, captured via `ingest.sh:13`):
   - `logs/ingest-2026-11-30.log:166`: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `... row=40 dropped: amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611`: `... row=64 dropped: amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754`: `... row=80 dropped: amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025`: `... row=92 dropped: amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203`: `... row=101 dropped: amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `... row=104 dropped: amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605`: `... row=55 dropped: amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786`: `... row=78 dropped: amount "2,017.48" is not a number`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**. Bank minus ours: 1482913.27 − 1463391.02 = **19522.25**. Exact match. A grep for `is not a number` returns exactly these 9 lines.

2. **The validation regex that rejects them** (the cause):
   - `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   - Preceded by the only cleanup of amount at `lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`. Nothing removes commas.
   - The drop is silent in the output: `parse.awk` writes the WARN to stderr, and `bin/ingest.sh:13` sends it to the log. `totals.txt` gets no indication, and the summary has no dropped count.

3. **Parse drop accounting is consistent.** For batches shown in the log, `rows = accepted + dropped` holds. Example: `logs/ingest-2026-11-30.log:14` `rows=150`, `:21` `accepted=146 dropped=4` (one bad date at `:15`, three dedupe at `:16-18`). Each line-count reconciles, so no other silent drop path is visible.

4. **Documented contract.** `README.md:7-10` says every `*.csv` is `id;date;payee;amount` and the total is over cleaned, parsed, validated rows. Nothing in the README says amounts are plain numbers only; the thousands separators in the bank's files are the unhandled input.

5. **Dedupe drops are numerous but seem correct.** There are 374 `WARN  dedupe ... duplicate id` lines (`grep -c dedupe`). Since the total reconciles to the 9 comma rows alone, the dedupe drops contribute nothing to the gap. That is evidence they are real mirror re-sends, not lost money.

## Hypotheses

- **H1 (strong, matches exactly):** Amounts with `,` thousands separators are rejected by `parse.awk:14`. Fix: strip commas before validation, e.g. in `parse.awk` next to line 5, `gsub(/,/, "", amount)`. Test: feed a row `TX-x;2026-11-30;payee;1,204.50` through `clean.awk | parse.awk` and confirm it passes as `TX-x;2026-11-30;1204.50`. Also rerun against the log arithmetic: nine rows should now be accepted.
- **H2 (not supported):** The `ERROR cache stale entry evicted` lines (e.g. `logs/ingest-2026-11-30.log:19`) or the `mirror timeout` retries (e.g. `:1602`) caused missing rows. The amount gap is fully explained by H1, and per-batch counts reconcile, so they look like noise.

## Open questions

- Is the comma always a thousands separator (dot decimal), or can a batch use a comma decimal (`1204,50`)? Unknown: the batch files are gone. A safe fix should handle the thousands form and reject or flag the comma-decimal form, not silently mis-scale it.
- Are there rows with a leading currency sign or spaces that would still fail? The log shows only the nine comma cases in the "not a number" category.
- The `bad date ""` (e.g. `:15`, `:146`) and `empty id` (e.g. `:216`) drops are not in the gap. They are presumably blank or trailing rows. Not confirmed against the bank statement, but the exact match suggests they carry no bank amount.
- The log does not record the `sum.awk` output or the number of records; `out/totals.txt` is not in the repo. The 19522.25 figure is inferred from the bank statement minus our total as reported.

## Where to look first

1. `lib/parse.awk` lines 5 and 14: the amount cleanup and the validation regex. This is where the fix belongs.
2. `logs/ingest-2026-11-30.log` `grep "is not a number"`: the nine rows and the arithmetic above.
3. `README.md:7-10`: the documented input contract, which the fix should keep true.

## Not examined

- `lib/dedupe.awk` and the 374 dedupe drops in detail: they do not affect the gap, and the batch files that would show whether any collided ids were distinct transactions are gone.
- `lib/sum.awk`: the sum logic is trivial (`total += $3`) and the gap is fully explained by the parse drops.
- Git history: there is one commit (`7e6985b task t1_needle`), so there is no earlier version to compare against.
- Batch files: deleted per `README.md:12`, so the raw CSVs could not be checked.
