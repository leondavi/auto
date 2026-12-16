# Findings: 2026-11-30 ingest shortfall

**Summary:** Cause found. `lib/parse.awk` rejects amounts written with a thousands separator (e.g. `"1,204.50"`). On 2026-11-30, 9 such rows were dropped, and they add up to exactly 19522.25 = 1482913.27 − 1463391.02. The fix goes in `lib/parse.awk`: strip the commas before validating.

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` — this regex allows only digits and a dot, so `1,204.50` fails and the row is dropped (`lib/parse.awk:15-16`).
2. The log has exactly 9 "is not a number" drops, and every one has a comma thousands separator:
   - `logs/ingest-2026-11-30.log:166` — `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322` "2,310.00", `:611` "1,050.75", `:754` "3,999.99", `:1025` "1,120.00", `:1203` "1,486.20", `:1463` "5,000.00", `:1605` "1,333.33", `:1786` "2,017.48"
   - Sum: 1204.50+2310.00+1050.75+3999.99+1120.00+1486.20+5000.00+1333.33+2017.48 = **19522.25**, which matches the reported difference to the cent.
3. The other drops in the log are counted below. They look legitimate and are not needed to explain the gap:
   - 374 × `WARN dedupe ... dropped: duplicate id`: these are mirror re-sends, and the README says ids are unique.
   - 29 × `bad date`, e.g. `:15` `WARN  parse   row=107 dropped: bad date ""`.
   - 7 × `empty id`, e.g. `:216`.
   - Also present: ERROR upload/cache and WARN mirror lines. They don't affect totals.
4. `lib/sum.awk:4` — `  total += $3` — if a comma got through unstripped, awk would read `1,204.50` as 1. So the commas must be removed in parse, not just accepted by the regex.

## Hypotheses
- Proven by the exact arithmetic match: the shortfall is entirely the 9 comma-formatted amounts.
- Suggested fix in `lib/parse.awk`: after the trim on line 5, add `gsub(/,/, "", amount)`. Validation and output then use the cleaned value. A stricter alternative is to remove commas only when they match `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`.
- Test: build a batch dir with a header plus rows such as `TX-1;2026-11-30;X;1,204.50` and `TX-2;2026-11-30;Y;10.00`, then run `sh bin/ingest.sh <dir> <outdir>`. The expected result is `total 1214.50` and `records 2`.

## Open questions
- Can the bank send other formats, such as quoted amounts, `1.204,50` (EU style), or a currency symbol? Nothing like that appears in this log.
- The per-batch `dropped=N` INFO lines include dedupe drops (`:21` batch 0002 `dropped=4` = 1 parse + 3 dedupe). These lines come from a component not in this repo.

## Where to look first
- `lib/parse.awk` (lines 4-18): the fix goes here.
- `lib/sum.awk`: confirms the amount must be comma-free before it is summed.

## Not examined
- The dedupe drops were not verified individually against the batch data, which no longer exists. They were not needed because the gap is fully explained.
- INFO/DEBUG lines from fetch, cache and gc were not reviewed beyond a sample.
