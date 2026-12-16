# Findings: 2026-11-30 ledger total is short by 19522.25

## Summary

The cause is proven from the log. Nine rows whose amounts use a thousands separator (for example `"1,204.50"`) were rejected by the amount check in `lib/parse.awk`. Their amounts sum to exactly the gap: 1482913.27 − 1463391.02 = 19522.25. The fix belongs in the amount handling in `lib/parse.awk` (or normalising amounts in `lib/clean.awk`), not in dedupe or sum.

## Observations

1. **Final totals line** (`logs/ingest-2026-11-30.log:2768`):
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   and (`logs/ingest-2026-11-30.log:2770`):
   `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   So 48685 − 48266 = 419 rows were not summed. The run reported exit=0 despite this.

2. **The amount check rejects separators** (`lib/parse.awk:14`):
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This only accepts plain digits with an optional decimal part, so `1,204.50` fails it. The rejection is logged on stderr (`lib/parse.awk:15`) and the row is dropped (`next`) before dedupe and sum.

3. **The nine rejected amounts** (all `WARN parse`, from the log):
   - `logs/ingest-2026-11-30.log:166` `amount "1,204.50"`
   - `logs/ingest-2026-11-30.log:322` `amount "2,310.00"`
   - `logs/ingest-2026-11-30.log:611` `amount "1,050.75"`
   - `logs/ingest-2026-11-30.log:754` `amount "3,999.99"`
   - `logs/ingest-2026-11-30.log:1025` `amount "1,120.00"`
   - `logs/ingest-2026-11-30.log:1203` `amount "1,486.20"`
   - `logs/ingest-2026-11-30.log:1463` `amount "5,000.00"`
   - `logs/ingest-2026-11-30.log:1605` `amount "1,333.33"`
   - `logs/ingest-2026-11-30.log:1786` `amount "2,017.48"`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**, the exact gap.

4. **Other drops, which do not explain the gap** (grep counts over the log):
   - 36 rows dropped for `empty id` or `bad date ""` (`WARN parse`, e.g. `logs/ingest-2026-11-30.log:15` `bad date ""`, `:216` `empty id`).
   - 374 rows dropped as `WARN dedupe ... duplicate id` (e.g. `logs/ingest-2026-11-30.log:16`, `:17`, `:18`).
   - 9 + 36 + 374 = 419, which matches rows_read − records. The 36 and 374 drops are not part of the gap.

5. **Batch accept/drop counts** (`logs/ingest-2026-11-30.log:7`, `:21`, ...): e.g. `parse   batch=0002 accepted=146 dropped=4` (`:21`). The per-batch `dropped=` counts appear in the log but do not indicate the dollar value lost.

6. **The script does not fail on rejected rows** (`bin/ingest.sh:11-15`): the pipeline writes `out/totals.txt` whatever the parse/dedupe stage drops; `set -eu` does not catch awk's `next`-based drops. Parse warnings go to `$log` via `2>>"$log"` (`bin/ingest.sh:13`), and `log` defaults to `/dev/stderr` (`bin/ingest.sh:9`).

7. **README claim** (`README.md:7-10`): "Rows are cleaned, parsed and validated, duplicates ... are dropped by transaction id" and "Transaction ids are unique across all batches." The 374 dedupe drops show ids recurring across batches (e.g. `TX-121222` at `logs/ingest-2026-11-30.log:29`). I could not confirm whether these are true bank mirror re-sends or genuinely distinct transactions, because the batch files are gone and the log does not print amounts for dedupe drops.

## Hypotheses

- **H1 (strong, matches the numbers exactly):** `parse.awk`'s amount regex rejects comma thousands separators, so those 9 valid transactions are excluded from the sum. The fix is to strip commas from `amount` before validation, e.g. `gsub(/,/, "", amount)` in `lib/parse.awk` near line 5, or normalise in `lib/clean.awk`. Test: rerun the pipeline on a synthetic batch containing `1,204.50` and confirm it is counted as 1204.50.
- **H2 (secondary, not verified):** the dedupe-by-id step could be dropping legitimate rows if transaction ids are reused across batches, contrary to the README. This would also affect totals, but it does not explain the reported gap, which is fully accounted for by H1. Worth checking separately since README says ids are unique.

## Open questions

- Are the 36 `empty id` / `bad date ""` rows real transactions? They are not part of the gap, so the bank total apparently excludes them, but this is inferred, not checked.
- Whether the 374 dedupe drops are true re-sends (same amount) or distinct transactions sharing an id. The log has no amounts for them.
- Whether the bank's 1482913.27 counts exactly these 9 rows the way they are written (e.g. `1,204.50` = 1204.50). The arithmetic match strongly suggests yes.
- Which `rows=` count per batch and whether any other source of comma amounts exists in other nights (not checked; only the 2026-11-30 log is present).

## Where to look first

1. `lib/parse.awk` lines 4-5 and 14: where `amount` is extracted, trimmed, and validated. This is where the comma normalisation belongs.
2. `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786: the nine dropped comma amounts.
3. `logs/ingest-2026-11-30.log` lines 2768-2770: the total and exit status.
4. `bin/ingest.sh` lines 11-15: pipeline; no check on drop counts.

## Not examined

- `git log` / `git diff` history of `lib/parse.awk`: not checked whether the regex was recently changed. The repo has one commit (`ed15040 task t1_needle`), so history is unlikely to help.
- The full 197 KB log: I searched it for the relevant categories (WARN parse/dedupe, ERROR, INFO summary lines) rather than reading every line. The `fetch`/`cache`/`upload` ERROR and DEBUG lines (HTTP 503 retries, stale cache evictions) were not analysed; they do not change the row counts reported above but could be relevant to whether the input batches were complete. Not verified.
- No code was run. The awk scripts were read, not executed; the arithmetic check uses the amounts quoted in the log.
- No repository files were changed.
