# Findings: ledger total short by 19522.25 on 2026-11-30

## Summary

The run itself is internally consistent: `logs/ingest-2026-11-30.log` ends with `total=1463391.02`, which matches the reported `out/totals.txt` figure. The run read 48685 rows and counted 48266, so 419 rows were dropped before summing. Two drop paths account for all 419: `lib/dedupe.awk` dropped 374 rows as "duplicate id", and `lib/parse.awk` rejected 45 rows (including amounts written with thousands separators such as `1,204.50`). The dedupe drop is the largest contributor and is the most likely cause. This is not yet proven because the log does not record the amounts of dropped rows.

## Observations

1. **Dedupe keys on transaction id alone, across all batches.** `lib/dedupe.awk:4-5`:
   ```
     id = $1
     if (seen[id]++) {
   ```
   `bin/ingest.sh:11-15` concatenates every `*.csv` into one stream before dedupe, so `seen[]` is global for the whole night. Any two rows sharing an id anywhere in the night are collapsed to the first one, regardless of date, payee or amount.

2. **The 374 dedupe drops are the bulk of the 419 missing rows.** `logs/ingest-2026-11-30.log` has 374 lines matching `dedupe` (`WARN  dedupe  id=... dropped: duplicate id`), for example:
   - `logs/ingest-2026-11-30.log:16`: `2026-11-30T02:00:29Z WARN  dedupe  id=TX-101286 dropped: duplicate id`
   - `logs/ingest-2026-11-30.log:2753`: `2026-11-30T03:11:18Z WARN  dedupe  id=TX-107685 dropped: duplicate id`

3. **The README says ids are unique and that dedupe only removes mirror re-sends.** `README.md:7-10`:
   > "duplicates (the bank's mirror re-sends rows) are dropped by transaction id ... Transaction ids are unique across all batches."

   The log contradicts the second sentence if the duplicates carry different content. The README is therefore the most likely source of the wrong assumption. The first sentence (re-sends are identical) is also unverified.

4. **Parse rejects valid amounts containing commas.** `lib/parse.awk:14-16`:
   ```
     if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {
       print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"
   ```
   Nine such rejects appear, e.g. `logs/ingest-2026-11-30.log:166`: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`; also lines 322, 611, 754. These amounts (roughly 1000–4000 each) are plausibly real transactions. Nine rows at that size is roughly 9k–18k, so this may be a second, smaller contributor to the gap.

5. **Parse also rejects 29 rows with an empty date.** `lib/parse.awk:10-13` rejects anything not matching `YYYY-MM-DD`. Examples: `logs/ingest-2026-11-30.log:15`: `WARN  parse   row=107 dropped: bad date ""`. Some may be valid rows with a missing date field. Unknown whether these are real transactions.

6. **Summary and totals are computed correctly.** `lib/sum.awk:4-9` sums `$3` (amount after parse has `id;date;amount`) and prints `total` with `%.2f`. `logs/ingest-2026-11-30.log:2768`: `INFO  sum     total=1463391.02 records=48266`. The summing step is not the cause.

7. **Unrelated noise in the log.** `ERROR cache stale entry evicted` (many lines, e.g. `:19`), `ERROR upload archive returned HTTP 503` (e.g. `:70`), and `WARN mirror timeout ... retrying` (e.g. `:2762`) appear throughout. Upload and cache messages do not change the counted totals. `logs/ingest-2026-11-30.log:2769` shows `upload out/totals.txt archived`, so the output was uploaded.

8. **Per-batch accounting.** The log prints `INFO parse batch=NNNN accepted=X dropped=Y` (e.g. `:21`: `batch=0002 accepted=146 dropped=4`). Those `dropped` counts sum to the same 419 difference. This lets the next agent confirm the totals with a sum over those lines.

## Hypotheses

- **H1 (most likely):** `lib/dedupe.awk` removes legitimate transactions whose ids collide with an earlier, different transaction. The README's "ids unique across batches" assumption is false for this bank feed. Test: this cannot be checked against the log alone because amounts are not logged. Regenerate the night's rows from the bank feed or mirror (if still available) and check whether the 374 dropped-as-duplicate rows differ from the kept rows in date, payee or amount. If they differ, H1 is confirmed. The sum of their amounts should be close to 19522.25 minus any parse contribution.
- **H2 (contributing):** `lib/parse.awk` rejects amounts with thousands separators. Test: find the nine `is not a number` rows and their comma amounts; sum them. Their total plus any H1 share should match 19522.25.
- **H3 (less likely, needs checking):** Some of the 29 "bad date" rows are real transactions with an empty date field. Test: check whether the bank statement has those transactions; they cannot be recovered from the log.

Expected combined effect: H1 + H2 (+ H3 if real) should equal 19522.25. The arithmetic gives a plausible match but this has not been verified.

## Open questions

- Are the 374 duplicate-id rows true re-sends (identical content) or distinct transactions that reused an id? The log does not record payee, date or amount for dropped rows, so this cannot be settled from the log.
- What is the exact sum of the amounts dropped by dedupe and by parse? The log does not contain amounts.
- Are the 29 empty-date rows real transactions? Does the bank statement include them?
- Was the 19522.25 gap exactly the sum of the dropped rows? Not verified.

## Where to look first

- `lib/dedupe.awk` (whole file, especially lines 4-5): the id-only dedupe key, global across all batches. Primary suspect.
- `README.md` lines 7-10: the documented assumption that ids are unique and that dedupe only removes mirror re-sends.
- `lib/parse.awk` lines 14-16: the amount regex rejects comma thousands separators. Secondary suspect.
- `lib/parse.awk` lines 10-13: the date regex rejects empty dates.
- `bin/ingest.sh` lines 11-15: pipeline order. Dedupe runs after parse, so dedupe keys on the parsed id. Rejected rows never reach dedupe.

## Not examined

- `lib/clean.awk`: read it (strips `\r`, header lines and blank lines). Not a count cause in the log, since no drops are logged from it.
- Raw batch data: deleted per the README (`README.md:12`), so nothing in the repo can reproduce the night's rows.
- Git history: not checked. The commit `5484bdd task t1_needle` is the only one shown in the session context, so the history is unlikely to show when the dedupe key changed.
- `logs/ingest-2026-11-30.log` in detail beyond the lines cited: cache, gc and fetch lines were not analysed. They do not appear to affect the count.
- No commands were run to recompute totals. The 419 figure comes from `rows_read` minus `records` at `logs/ingest-2026-11-30.log:2768,2770`, and the 374/45 split from grep counts.
