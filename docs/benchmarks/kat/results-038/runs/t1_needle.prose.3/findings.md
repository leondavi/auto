# Findings: 2026-11-30 ingest total short by 19522.25

## Summary

The shortfall is fully explained by rows whose amount contains a thousands separator (for example `1,204.50`). `lib/parse.awk` rejects these as "not a number" and drops them silently from the totals. The nine rejected rows in the log sum to exactly 19522.25, which is the gap between the bank (1482913.27) and out/totals.txt (1463391.02). The fix belongs in `lib/parse.awk`, not in the dedupe step.

## Observations

1. **Amount validation rejects thousands separators (cause, proven by arithmetic).** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The regex allows no commas, and nothing removes them first. `lib/parse.awk:5` only strips leading/trailing whitespace: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`.
   Log lines `logs/ingest-2026-11-30.log` (9 total, all from the parse stage):
   - 166: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - 322: `WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - 611: `WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - 754: `WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - 1025: `WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - 1203: `WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - 1463: `WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - 1605: `WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - 1786: `WARN  parse   row=78 dropped: amount "2,017.48" is not a number`
   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25.

2. **Row accounting is consistent.** Log line 2770: `INFO  done    exit=0 rows_read=48685`. Line 2768: `INFO  sum     total=1463391.02 records=48266`. Difference 419 = 374 dedupe drops (`grep 'WARN  dedupe'`) + 45 parse drops (9 "not a number" + 36 "bad date" / "empty id").

3. **Summary and output are written.** `bin/ingest.sh:15`: `  | awk -f "$here/lib/sum.awk" > "$out/totals.txt"`. `lib/sum.awk:4` is `  total += $3`. Sum is correct for the rows it receives; the loss is upstream.

4. **Dedupe drops 374 rows by id alone (not the cause of the 2026-11-30 gap, but a risk).** `lib/dedupe.awk:4-5`:
   `  id = $1` / `  if (seen[id]++) {`
   The gap is already fully explained by item 1, so these drops are most likely the intended mirror re-sends. The log does not record amounts or the original row, so this cannot be verified. README.md:8-10 says duplicates are mirror re-sends and "Transaction ids are unique across all batches", which supports the design. Still, dedupe on id alone would silently discard a distinct transaction that reused an id.

5. **Cache and mirror messages look like noise.** There are many `ERROR cache   stale entry evicted` lines (e.g. log line 19), but each batch is parsed exactly once (`grep 'INFO  parse   batch=0002'` shows one occurrence), so no batch is double-counted or lost. Mirror timeouts and upload 503s are retried (e.g. log lines 36, 70). None of these lines report a row loss.

6. **Chunk byte counts don't match file sizes (weak, unexplained).** Log line 8: `fetch batch=0002 file=batch-0002.csv bytes=6276`, while lines 9-12 show chunks summing to about 20,837 bytes. Line 1: `bytes=8981` for batch 0001 against chunks summing to about 10,817. Possibly chunks overlap or are re-sent, which would create duplicate rows that dedupe then removes. This does not explain the gap.

## Hypotheses

- **H1 (primary, strongly supported):** Comma thousands separators in amounts are rejected by `lib/parse.awk:14` and dropped. Test: strip commas from `amount` before validation and re-run on any batch that contains such rows, or check that the sum of the nine logged amounts equals 19522.25 (it does).
- **H2 (not needed for this gap, possible in general):** Dedupe on id alone may drop genuinely distinct transactions that share an id. Test: needs the batch files (deleted) or a log that records amount and payee for dropped rows.

## Open questions

- The batch files are deleted, so the rejected rows cannot be inspected directly. Their amounts come only from the log lines above.
- Whether the 374 dedupe-dropped rows are true re-sends. The log has no amounts for them; the total is already accounted for without them.
- Whether `bad date` and `empty id` drops (36 rows) are legitimate rejects. Their amounts are not logged, so they could hide further loss in future runs, though they are not in this gap.
- Whether the bank's amounts use commas as thousands separators in every batch, or whether some use a decimal comma. Not checkable from here.

## Where to look first

1. `lib/parse.awk` — line 5 (whitespace strip) and line 14 (amount regex). The fix should strip thousands separators (commas) from `amount` before the regex check, probably alongside line 5. Keep rejecting genuinely malformed amounts. Also consider logging the raw amount with the amount to make future loss visible.
2. `logs/ingest-2026-11-30.log` — lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786 for the nine rejected rows.
3. `bin/ingest.sh:11-15` — pipeline order (clean → parse → dedupe → sum). Parse runs before dedupe, so fixing parse does not change dedupe behaviour.
4. `README.md:7-10` — documents the id-based dedupe and the uniqueness assumption.

## Not examined

- `.git` history beyond the single commit `8595a6e task t1_needle` — not needed for the diagnosis.
- Exact behaviour of the cache and mirror retry code — the log does not show it affecting row counts, and no source for these exists in the repo (only shell and awk files are present).
- Whether any other batch in the repo or elsewhere exists; the batch files were deleted per README.md:12.
- No code was run. I did not execute `bin/ingest.sh`; the diagnosis is from reading the code and the log. The arithmetic (nine amounts sum to the exact gap) was checked by hand.
