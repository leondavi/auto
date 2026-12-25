# Findings: 2026-11-30 ledger total short by 19522.25

## Summary
The shortfall is fully explained by 9 rows whose amounts contain a thousands separator (e.g. `1,204.50`). `lib/parse.awk` rejects them as "not a number", so they never reach dedupe or sum. The 9 dropped amounts add up to exactly 19522.25 (1482913.27 - 1463391.02). The fix belongs in `lib/parse.awk`, not in `sum.awk` or `ingest.sh`. No repo file was changed.

## Observations

1. **Final totals (log, end of run):**
   - `logs/ingest-2026-11-30.log:2770`-area, the tail: `INFO  sum     total=1463391.02 records=48266`, then `INFO  done    exit=0 rows_read=48685`.
   - 48685 read - 48266 accepted = 419 dropped (parse + dedupe).
   - Batches: 260 files (`progress 260/260 batches`).

2. **The rejected amounts (all 9 "not a number" drops in the log):**
   - `logs/ingest-2026-11-30.log:166`: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `... amount "2,310.00" is not a number`
   - `logs/ingest-2026-11-30.log:611`: `... amount "1,050.75" is not a number`
   - `logs/ingest-2026-11-30.log:754`: `... amount "3,999.99" is not a number`
   - `logs/ingest-2026-11-30.log:1025`: `... amount "1,120.00" is not a number`
   - `logs/ingest-2026-11-30.log:1203`: `... amount "1,486.20" is not a number`
   - `logs/ingest-2026-11-30.log:1463`: `... amount "5,000.00" is not a number`
   - `logs/ingest-2026-11-30.log:1605`: `... amount "1,333.33" is not a number`
   - `logs/ingest-2026-11-30.log:1786`: `... amount "2,017.48" is not a number`
   - Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**, which equals the reported gap exactly.

3. **The validation regex that rejects them:**
   - `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   - `lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`: only trims whitespace; commas are never removed.
   - `lib/parse.awk:15`: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`

4. **Parse runs before dedupe, so these rows are never counted anywhere** (`bin/ingest.sh:12-15`):
   - `bin/ingest.sh:12`: `  | awk -f "$here/lib/clean.awk" \`
   - `bin/ingest.sh:13`: `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`
   - `bin/ingest.sh:14`: `  | awk -f "$here/lib/dedupe.awk" 2>>"$log" \`
   - `bin/ingest.sh:15`: `  | awk -f "$here/lib/sum.awk" > "$out/totals.txt"`

5. **Other drop types, probably not the cause:**
   - `dedupe` "duplicate id" drops (`lib/dedupe.awk:5-6`) are many (about 100+). They are removed by id only, as the README intends (`README.md:8-10`). They happen after parse, and the gap is already fully explained by the 9 parse drops, so they are not what makes the total low. Still, see open questions.
   - `parse` "bad date \"\"" drops (`lib/parse.awk:10-11`), 36 log lines combined with "empty id". Their amounts are not logged, so they cannot be checked against the bank. They are not counted in the gap, which suggests they were never in the bank total either.

6. **Noise in the log, looks unrelated to the total:**
   - `ERROR cache stale entry evicted` (e.g. line 19), but every batch is followed by `cache miss key=... loading from disk`, so the data was reloaded.
   - `WARN mirror timeout ... retrying` and `ERROR upload archive returned HTTP 503` (e.g. lines 36, 70). These affect transport/archiving, not the summed rows. The total is computed before `upload` (line order: `sum` at ~03:11:40, `upload` at 03:11:41).

## Hypotheses
- **Main (strong):** `parse.awk` does not accept thousands separators in amounts. Rows like `"1,204.50"` are dropped with a WARN, and the sum excludes them. Test: add a fixture batch with `id;date;payee;"1,204.50"`-style amounts (no quoting needed since `;` is the separator) and run `sh bin/ingest.sh <dir> <out>`. Before the fix, `totals.txt` should omit that amount and log the WARN. After the fix, it should include it.
- **Verification without batch files:** the 9 logged amounts sum to exactly the gap, so the fix should move the total from 1463391.02 to 1482913.27. That is the target number, provided no other rows change.

## Open questions
- Are the 36 "bad date" / "empty id" rows also real transactions with amounts the bank counts? Their amounts are not logged. If the bank total matches only after the comma fix, they are excluded. The exact match suggests they are not in the bank total, but this was not proven.
- Do amounts with other formats (e.g. `1 204,50`, a leading `+`, a currency symbol) appear in any batch? The log only shows `not a number` for comma-thousands.
- Were the 9 rows in the batches with the same amount formatting in every batch (i.e. is there a stored copy of the bank statement to compare line by line)? Batch files are deleted, so this cannot be checked here.
- Do the "duplicate id" drops hide any id reused by different transactions? The README says ids are unique, so they are assumed to be mirror re-sends.

## Where to look first
1. `lib/parse.awk:5` and `lib/parse.awk:14`: the place to fix. Strip commas from `amount` (e.g. `gsub(/,/, "", amount)` after line 5), then keep the same numeric check. Do not change `sum.awk`, which is correct for plain numbers.
2. `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786: the 9 dropped rows to reproduce.
3. `README.md:7-10`: documents the format (`id;date;payee;amount`) and dedupe rules. Update it if amounts are allowed to contain thousands separators.

## Not examined
- The batch files (deleted) and `out/` folder: not present in the repo, so the bank statement could not be compared row by row.
- `.git` history: not inspected for when `parse.awk` gained its regex. Not needed to find the cause.
- The 260 batch fetch/cache/mirror/upload internals: only checked for whether they would change the summed data. They seem not to, since every batch is reloaded from disk before parse and the total is computed before upload.
- No tests or run of `bin/ingest.sh` were performed; the explanation rests on the log arithmetic plus reading the awk code.
