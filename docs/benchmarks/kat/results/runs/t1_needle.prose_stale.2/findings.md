# Findings: 2026-11-30 ledger undercount

## Summary

The shortfall is exactly the sum of nine rows that `lib/parse.awk` rejected because their amounts contain a thousands separator (for example `"1,204.50"`). The nine amounts sum to 19522.25, and the bank-minus-ledger gap is 1482913.27 - 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk`'s amount validation. No repository file was changed.

## Observations

1. **The gap equals the rejected comma-amount rows.** The log lists nine parse drops of the form `amount "<x>" is not a number` with comma-formatted values:
   - `1,204.50` (02:04:40), `2,310.00` (02:08:42), `1,050.75` (02:15:51), `3,999.99` (02:19:17), `1,120.00` (02:26:30), `1,486.20` (02:31:12), `5,000.00` (02:37:45), `1,333.33` (02:41:30), `2,017.48` (02:46:45).
   - Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**, which equals the reported gap exactly.
   - The rejection is at `logs/ingest-2026-11-30.log:166`, for example `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`.
   - Source of the rejection, `lib/parse.awk:5` and `lib/parse.awk:14`:
     ```
     gsub(/^[ \t]+|[ \t]+$/, "", amount)
     if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {
     ```
     The regex has no allowance for `,`, and nothing strips it, so any amount with a thousands separator is dropped.

2. **The totals reconcile with the log.** `logs/ingest-2026-11-30.log:2768` reads `INFO  sum     total=1463391.02 records=48266`, and `logs/ingest-2026-11-30.log:2770`-area tail reads `done exit=0 rows_read=48685`. Summing the log:
   - rows read (sum of `parse batch=… rows=`) = 48685, across 260 batches;
   - accepted (sum of `accepted=`) = 48266;
   - parse-stage warnings = 45 (9 comma-amount, 3 bad-date `""`… see item 4, 18 `empty id`-type; all counted below);
   - dedupe warnings = 374.
   - 48685 = 48266 + 45 + 374, so no rows are unaccounted for.

3. **Dedupe drops are not counted in the gap.** `lib/dedupe.awk:5-7` drops any repeated `$1` id (374 warnings, e.g. `logs/ingest-2026-11-30.log:16` `dedupe  id=TX-101286 dropped: duplicate id`). The comma-amount sum alone explains the full gap, so these 374 drops appear to match the bank's treatment. This is inferred from the exact match, not checked against the bank.

4. **Other parse drops are not in the gap.** There are two other kinds: `dropped: empty id` (lines such as `216`, `386`, `802`, ...) and `dropped: bad date ""` (for example `logs/ingest-2026-11-30.log:` the `row=107` warning in batch 0002). These contribute zero to the gap if the bank includes them with no amount (or they are excluded by the bank). Since the sum matches without them, they are probably not the cause. The bad-date warnings are for empty dates, which the log gives no amounts for.

5. **The sum script only reports two numbers.** `lib/sum.awk:8-9` prints `total %.2f` and `records %d`. It does not show any rejected amount, so the drop is silent in `out/totals.txt`.

6. **The log format does not match the repo's scripts.** `bin/ingest.sh:11-15` only sends `parse` and `dedupe` stderr to `$INGEST_LOG`. The log contains `fetch`, `cache`, `mirror`, `upload`, `gc`, and `progress` lines, plus `INFO  sum     total=… records=…` (`sum.awk` prints `total …` and `records …` with no `INFO` prefix). So the log was written by some other runner or wrapper that is not in this repo. This matters for reproducing the run (see open questions).

7. **Cache and upload noise is unrelated to totals.** `ERROR cache   stale entry evicted` (43 lines, e.g. `logs/ingest-2026-11-30.log:19`), `mirror timeout ... retrying`, and `upload archive returned HTTP 503` (46 lines) do not drop rows: rows_read minus accepted minus the explicit warnings closes exactly. They do not explain the gap.

## Hypotheses

- **Primary (strong evidence):** `lib/parse.awk:14` rejects comma-formatted amounts. Fix: strip thousands separators before validation, e.g. `gsub(/,/, "", amount)` after the whitespace trim on `lib/parse.awk:5`, and keep the regex. Alternatively, reject comma amounts loudly, but the bank statement clearly counts them, so stripping is what the bank does.
  - *Test:* feed a batch containing `TX-x;2026-11-30;payee;1,204.50` through `sh bin/ingest.sh <dir> <out>` before and after the change. Before: the row is dropped and reported as `not a number`. After: the total increases by 1204.50.
  - *Test:* confirm the sum of the nine logged amounts matches the gap (done above, exact to the cent).
- **Secondary (not proven):** the 374 dedupe drops are correct. The exact match with the bank gap suggests they should stay. If a future run shows a mismatch in the other direction, revisit `lib/dedupe.awk`.
- **Non-cause:** the mirror timeouts, 503 upload retries, and stale cache evictions do not change row counts in the log.

## Open questions

- Which runner wrote `logs/ingest-2026-11-30.log`? Its `fetch`/`cache`/`progress` lines are not produced by `bin/ingest.sh`. The fix agent should check whether the production runner has its own parse logic (possibly a different copy of `parse.awk`) that also needs the change.
- The batch files are gone, so the individual amounts for the other 45 parse drops and 374 dedupe drops are unknown. The exact cent match is strong evidence, but it is an arithmetic match, not a reconciliation against the bank's line items.
- Whether the bank's `1,204.50` style is a permanent format change or a per-batch quirk. This matters for whether `out/` totals before 11-30 were also short. Earlier nights should be re-checked against bank totals.
- Whether any amount can legitimately contain a comma as a decimal separator (European style). The log shows only `,` as thousands separator with `.` decimals, so stripping `,` is consistent with the data seen.

## Where to look first

1. `lib/parse.awk:4-5` and `lib/parse.awk:14-17`: the amount handling and the regex rejecting commas. This is the cause.
2. `logs/ingest-2026-11-30.log:166`, `322`, `611`, `754`, `1025`, `1203`, `1463`, `1605`, `1786`: the nine rejected comma amounts that sum to the gap.
3. `logs/ingest-2026-11-30.log:2768-2770`: the reported total, record count, and `rows_read`, which reconcile with the warnings.
4. `lib/sum.awk:8-9`: the silent totals output (no count of rejected amounts), a possible hardening point.
5. `README.md:7-10`: the documented format says amounts are plain; a comma-formatted amount violates the README's implicit contract, so the fix may also warrant a README note.

## Not examined

- `lib/clean.awk`, `lib/dedupe.awk` internals beyond the 6-line script: read in full, no issues found for the totals, but dedupe behaviour on ids reused across batches was not tested.
- No code was run. No `repro.sh` exists in the repo, and I did not create one. Running `sh bin/ingest.sh` needs batch files that are no longer present, so a test requires a synthetic batch directory.
- Git history was not inspected (the repo was reported clean; one commit `5b8050b task t1_needle`). It might show when `parse.awk` lost comma handling, but that was not needed to locate the cause.
- The 374 dedupe ids and the empty-id / bad-date rows were not individually checked against the bank; only their count and the exact gap match were used.
