# Findings: 2026-11-30 ingest total short by 19522.25

## Summary

The cause is in `lib/parse.awk`: it rejects any amount containing a thousands separator (for example `1,204.50`), so those rows never reach the total. The nine logged rejections sum to exactly 19522.25, which is the gap between the bank (1482913.27) and out/totals.txt (1463391.02). The fix belongs in `lib/parse.awk`, not in the dedupe or sum stages.

## Observations

Most important first.

1. **The gap is fully explained by the nine comma-amount rejections.** Log lines and amounts:
   - `logs/ingest-2026-11-30.log:166` `amount "1,204.50"`
   - `logs/ingest-2026-11-30.log:322` `amount "2,310.00"`
   - `logs/ingest-2026-11-30.log:611` `amount "1,050.75"`
   - `logs/ingest-2026-11-30.log:754` `amount "3,999.99"`
   - `logs/ingest-2026-11-30.log:1025` `amount "1,120.00"`
   - `logs/ingest-2026-11-30.log:1203` `amount "1,486.20"`
   - `logs/ingest-2026-11-30.log:1463` `amount "5,000.00"`
   - `logs/ingest-2026-11-30.log:1605` `amount "1,333.33"`
   - `logs/ingest-2026-11-30.log:1786` `amount "2,017.48"`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**. Check: 1463391.02 + 19522.25 = 1482913.27, the bank figure. The amounts are read from the log's quoted field, so this is my arithmetic, not a computed total from the batches.

2. **The rejecting rule is in parse.awk.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   It only allows digits, an optional minus and an optional decimal part, so a comma fails. The warning on the line below it (`lib/parse.awk:15`) prints the rejected value, which is how the log captured it.

3. **Amount cleaning does not strip commas.** `lib/parse.awk:5`:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   This only trims spaces and tabs. Nothing normalises thousands separators in `lib/clean.awk` either (its only logic is CR removal, header removal and blank-line removal, `lib/clean.awk:2-4`). Commas are safe to strip from the amount field because the field separator is `;` (`lib/parse.awk:2`).

4. **The run itself reports success.** `logs/ingest-2026-11-30.log:2768`:
   `INFO  sum     total=1463391.02 records=48266`
   `logs/ingest-2026-11-30.log:2770`:
   `INFO  done    exit=0 rows_read=48685`
   Rows read 48685 = accepted 48266 + dropped 419. Dropped 419 = 374 duplicates + 36 bad-date/empty-id + 9 comma-amount. So the drop is silent at the summary level; only the WARN lines show it.

5. **Dedupe drops are numerous but do not explain the gap.** `lib/dedupe.awk:4-5` keys on `$1` (id) alone, and the log shows 374 `dropped: duplicate id` lines (for example `logs/ingest-2026-11-30.log:16`, `logs/ingest-2026-11-30.log:2753`). The amounts of dropped duplicates are not logged, so I could not verify them. The 19522.25 match suggests they are not the cause, but this is not proven.

6. **Bad-date and empty-id drops are unlogged in amount.** 36 lines (for example `logs/ingest-2026-11-30.log:15` `bad date ""`, `logs/ingest-2026-11-30.log:216` `empty id`). Their amounts are not in the log. They are not part of the 19522.25 gap, which implies the bank total also excludes them, or their amounts were zero or absent. This is an open question (see below).

7. **Noise that is probably unrelated.** `ERROR cache stale entry evicted` (for example `logs/ingest-2026-11-30.log:19`), `ERROR upload archive returned HTTP 503` (for example `logs/ingest-2026-11-30.log:70`), and `WARN mirror timeout` (for example `logs/ingest-2026-11-30.log:36`). These do not touch the sum.

8. **Pipeline wiring.** `bin/ingest.sh:11-15`: `cat "$src"/*.csv | clean | parse 2>>"$log" | dedupe 2>>"$log" | sum > "$out/totals.txt"`. The parse stage writes its WARN lines to stderr, which goes into the log, so the rejections are recorded.

9. **Documentation.** `README.md:8-10` says duplicates are dropped by id and "Transaction ids are unique across all batches." It says nothing about accepted amount formats. `README.md:12` says batch files are deleted after each run, so the originals are gone.

## Hypotheses

- **H1 (main, strongly supported):** Thousands-separated amounts (`"1,234.56"`) are rejected by the regex in `lib/parse.awk:14` and never summed. Evidence: the nine logged values sum to exactly the gap.
  - *Test:* Build a small fixture CSV in a temporary folder outside the repo (not in `/tmp` with redirection; use a subfolder you create under the work directory or pass paths) containing `id;date;payee;amount` rows with `1,204.50` and `1204.50`. Run `sh bin/ingest.sh <fixture-dir> <out-dir>` with `INGEST_LOG` pointed at a file. Expect the comma row to be dropped today and counted once the fix is in.
  - *Fix direction:* strip commas from `amount` in `lib/parse.awk` before the regex check (around line 5), e.g. add a `gsub(/,/, "", amount)` after the existing trim. Keep the regex strict otherwise.

- **H2 (less likely):** Some duplicate-id drops are distinct transactions with colliding ids, which would also under-count. Not supported by the arithmetic, since H1 alone matches the gap to the cent.
  - *Test:* impossible with the batch files gone; the log does not record amounts for duplicates.

## Open questions

- Do the 36 bad-date and empty-id rows carry amounts that the bank counts? The gap match suggests the bank excludes them, but this was not checked against the bank statement line items.
- Are the 374 duplicate drops correct? Their amounts are not logged, so a check would need the bank's line items or the mirror data.
- Are there other amount formats the bank may use (currency symbols, parentheses for negatives, leading `+`, or a comma as decimal separator) that are rejected silently? None appear in the 2026-11-30 log beyond the nine comma cases, but the log only shows the WARN lines.
- Should a fix also make rejected amounts loud in the summary (e.g. a count of dropped amounts in `sum`)? This is a design choice, not a bug.

## Where to look first

1. `lib/parse.awk:5` and `lib/parse.awk:14`: where the amount is cleaned and validated. This is the fix location.
2. `logs/ingest-2026-11-30.log:166-1786` (the nine `dropped: amount` lines) and `logs/ingest-2026-11-30.log:2768-2770` (sum and done): the evidence.
3. `lib/dedupe.awk:4-5`: only if you want to rule out the duplicate path with more care.

## Not examined

- **Batch files:** deleted per `README.md:12`, so they could not be read. All row-level claims come from the log.
- **Git history:** the repo has one commit (`ca3ca80 task t1_needle`), so there is no earlier version of the awk scripts to diff against.
- **Bank statement:** not in the repo; only the two totals from the report were used.
- **Not run:** I did not execute `bin/ingest.sh`, because the instructions allowed only read-only investigation and this repo has no fixture data. The arithmetic and the regex reading are verified by inspection and the log, not by running the pipeline.
- **Upload and cache errors:** `ERROR upload` and `ERROR cache` lines were sampled, not fully reviewed. They do not appear to affect the totals.
