# Findings

**Summary:** The shortfall is 1482913.27 - 1463391.02 = 19522.25. It equals, to the cent, the sum of the 9 rows that `lib/parse.awk` dropped because the amount contained a thousands separator (e.g. `1,204.50`). The fix belongs in `lib/parse.awk`, which should accept or normalize those amounts.

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The regex only accepts plain digits with an optional decimal part. A value like `1,204.50` fails it. Lines 15-16 then log a WARN and `next`, so the row never reaches the sum.
   - `lib/parse.awk:15` — `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
2. The log has exactly 9 such drops (grep `WARN +parse`, 45 parse warnings in total):
   - logs/ingest-2026-11-30.log:166 `amount "1,204.50"`
   - :322 `amount "2,310.00"`
   - :611 `amount "1,050.75"`
   - :754 `amount "3,999.99"`
   - :1025 `amount "1,120.00"`
   - :1203 `amount "1,486.20"`
   - :1463 `amount "5,000.00"`
   - :1605 `amount "1,333.33"`
   - :1786 `amount "2,017.48"`

   Sum: 1204.50+2310.00+1050.75+3999.99+1120.00+1486.20+5000.00+1333.33+2017.48 = **19522.25**. This matches the gap exactly.
3. The other 36 parse drops are `empty id` (7) or `bad date ""` (29). They are probably not part of this gap, because the 9 rows already explain it exactly. (The `bad date ""` rows are not explained, see Open questions.) Dropped rows are logged only as WARN, with no amount for the empty-id and bad-date cases.
4. `lib/dedupe.awk:5` — `  if (seen[id]++) {`
   This drops repeat ids, which is intended. README line 10 says "Transaction ids are unique across all batches", and the mirror re-sends rows. Hundreds of duplicate-id WARNs are in the log. They are not evidence of a bug, though duplicates were not verified to have the same amount.
5. `bin/ingest.sh:13` — `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`
   Stderr goes to `$INGEST_LOG`, which defaults to `/dev/stderr`. Dropped rows only show up as WARN lines, and nothing fails the run or reports a count. That is why the shortfall went unnoticed.
6. `lib/sum.awk:4` — `  total += $3`
   The sum is fine. It would give a wrong number for `1,204.50` if the value got through, because awk would read it as `1`. So parse.awk must strip commas, not just allow them.

## Hypotheses
- Cause (very likely, numerically confirmed): the bank started sending amounts with thousands separators, and parse.awk's strict number regex rejects them.
- Fix: in `lib/parse.awk`, before the validation at line 14, strip thousands commas from `amount`, e.g. `gsub(/,/, "", amount)`. It would be safer to only accept a well-formed grouping, e.g. `/^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$/`. Then print the normalized amount, so sum.awk gets `1204.50`.
- Test: build a small CSV with `1,204.50`, `2,310.00` and a plain amount, then run `sh bin/ingest.sh <dir> <outdir>`. Before the fix the commas are dropped with a WARN. After the fix they are counted. There is also a `repro.sh` permission hint, but no such file exists in the repo.
- Beware: if the file were really comma-decimal (`1.204,50`), the logic would differ. The log only shows `,` as the thousands separator with `.` as the decimal.

## Open questions
- What do the 29 `bad date ""` rows contain? They could be legitimate rows with a malformed date column (e.g. a shifted column, or a payee containing `;`), and they could also hide lost money. The amounts of the 9 comma rows alone explain the gap, so any such rows would have to net to zero. That makes it unlikely they matter for this bug, but the batch files are gone, so it can't be checked.
- Whether the 7 `empty id` rows are real transactions. The same applies to them.
- Whether the bank statement total includes anything else, such as negative amounts. The gap is exactly explained, so this is probably moot.

## Where to look first
- `lib/parse.awk:14` — the amount validation (the fix goes here).
- `logs/ingest-2026-11-30.log` — grep `is not a number` to see the 9 rows.
- `bin/ingest.sh` — optional hardening, such as reporting the number of dropped rows.

## Not examined
- The `INFO`/`DEBUG`/`ERROR` lines in the log (about 197 KB). I only searched the `dropped` WARN lines, because they fully explain the gap.
- Whether the duplicate ids carry different amounts from the originals. The batch files are gone, so this can't be checked.
- No files were run. The reproduction was not executed, and no test data exists.
