# Findings: ledger total short by 19522.25 on 2026-11-30

## Summary

The shortfall is fully explained by nine bank rows whose amounts use a thousands separator (for example `1,204.50`). `lib/parse.awk` rejects any amount containing a comma, so those rows are dropped with only a WARN line and never reach the total. The nine dropped amounts sum to exactly 19522.25, which equals the gap between the bank figure (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`, where the amount is validated. No repo files were changed.

## Observations

1. **The validation regex rejects commas.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   Its only accepted form is an optional minus, digits, and an optional decimal part. Nothing strips `,` from `amount` before this test. The only normalisation is on line 5, `gsub(/^[ \t]+|[ \t]+$/, "", amount)`, which trims whitespace only.

2. **The rejected rows are logged, and the log shows which ones.** `lib/parse.awk:15` writes the WARN to stderr:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   `logs/ingest-2026-11-30.log` has 9 such lines, all with comma amounts:
   - `02:04:40Z row=72 amount "1,204.50"`
   - `02:08:42Z row=40 amount "2,310.00"`
   - `02:15:51Z row=64 amount "1,050.75"`
   - `02:19:17Z row=80 amount "3,999.99"`
   - `02:26:30Z row=92 amount "1,120.00"`
   - `02:31:12Z row=101 amount "1,486.20"`
   - `02:37:45Z row=104 amount "5,000.00"`
   - `02:41:30Z row=55 amount "1,333.33"`
   - `02:46:45Z row=78 amount "2,017.48"`

3. **The nine amounts sum to the shortfall exactly.** The sum of the nine values above is 19522.25, and 1482913.27 − 1463391.02 = 19522.25. I checked both with awk arithmetic. This is the strongest evidence, and it means the bank total includes these rows and the dedupe drops do not account for the gap.

4. **Drop counts reconcile to the log totals.** Summing the per-batch lines over 260 batches gives `accepted=48266` and `dropped=419`, and `parse rows` totals 48685. That equals `rows_read=48685` on the final line. The 419 drops split into 45 parse WARNs and 374 `dedupe` WARNs. The 45 parse WARNs are 9 comma-amount rows, 29 `bad date ""` rows and 7 `empty id` rows. The dedupe drops and the bad-date/empty-id drops do not appear to affect the bank comparison, because the 19522.25 gap is exactly the comma rows.

5. **The total is written even though rows were lost.** `bin/ingest.sh:15` writes `out/totals.txt` from the sum stage with no check on drops, and `bin/ingest.sh:13-14` sends parse and dedupe WARNs to the log only. A run with dropped rows still exits 0. The final log line is `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`. The bug is therefore silent. Nothing alerts on a non-zero drop count.

6. **Other log lines are noise for this bug.** Lines such as `ERROR cache   stale entry evicted`, `ERROR upload  archive returned HTTP 503`, and `WARN  mirror  timeout` do not match any code in this repo. `bin/ingest.sh` has no fetch, cache, mirror, or upload stage. These lines do not seem to change the accepted/dropped counts, which reconcile without them.

7. **The log format does not match the repo code.** The log's sum line is `INFO  sum     total=1463391.02 records=48266`. `lib/sum.awk:8-9` prints `total %.2f` and `records %d`, which is a different format. The log's `fetch`/`cache`/`upload` lines are also not produced by `bin/ingest.sh`. The log was likely written by a different wrapper or an earlier version. The totals still agree with what `sum.awk` would compute from the accepted rows, but the exact log producer is unknown.

## Hypotheses

- **H1 (strong, arithmetic match):** `lib/parse.awk:14` rejects comma-thousands amounts, so every such row is dropped. Test: feed a row with `1,204.50` through `awk -f lib/parse.awk`. It should print the WARN and emit nothing. Then change the amount handling to remove commas, and confirm that `1,204.50` passes as `1204.50`. For the regression check, run `sh bin/ingest.sh <dir> <outdir>` on a fixture that includes comma amounts and check that `total` rises by the comma-row sum.
- **H2 (not supported by the arithmetic):** Dedupe over-drops legitimate rows. The 374 dedupe drops are not part of the gap, so this is unlikely for this night. It is still worth checking separately, because `README.md:10` says "Transaction ids are unique across all batches", and the drops were keyed on id alone.
- **H3 (not supported):** The fetch, cache, and mirror errors caused missing batches. The reconciliation shows all 260 batches were parsed and counted, so these errors did not drop data.

## Open questions

- The batch files were deleted, so I could not confirm the raw bytes of the nine rows. The exact comma amounts come from the log WARN text, which prints the trimmed `amount` value.
- Whether the bank's figure counts those rows at their face value (no sign or currency change) is inferred from the exact match, not confirmed against the statement.
- Whether other amount formats are also lost, such as `+12.00`, `12.`, `.50`, or a currency symbol. The log shows none of these, but the regex rejects all of them.
- Whether the 374 dedupe drops are correct. They are consistent with the bank total for this night, but I did not verify them against the statement.
- Why the log format differs from `lib/sum.awk`. This matters only if the log is used as a source of truth for future audits.

## Where to look first

- `lib/parse.awk:4-5` and `lib/parse.awk:14`. The amount is read from `$4`, trimmed on line 5, then rejected on line 14 if it contains a comma. The fix normally goes here, by removing commas from `amount` before the validation test. Keep the validation strict otherwise.
- `bin/ingest.sh:13` and `bin/ingest.sh:15`. These show that parse drops are not counted or surfaced, and that the run exits 0 with a short total. A fix could add a drop count check, or an exit code, but that is a separate decision.
- `logs/ingest-2026-11-30.log`, grep for `WARN  parse` (45 lines), to see every dropped parse row.
- `README.md:7-10`. This describes the input as `id;date;payee;amount`, with no mention of thousands separators. The README may need a note after the fix.

## Not examined

- `lib/clean.awk`, `lib/dedupe.awk`, and `lib/sum.awk` were read, but not tested beyond the arithmetic above. `clean.awk` strips CRs and header/blank lines. `dedupe.awk` keys on `$1` only. `sum.awk` adds `$3`. None of them appears to cause this gap.
- I did not run `bin/ingest.sh` end-to-end. I did not build a fixture. The batch files are gone, and I was not asked to write outside the repo.
- Git history: I did not review the history of `lib/parse.awk` to see when the comma rejection was added.
- The `out/` directory does not exist in the repo, so there is no `out/totals.txt` to compare against. The 1463391.02 figure comes only from the log.
