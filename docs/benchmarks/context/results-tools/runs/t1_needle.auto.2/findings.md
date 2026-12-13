# Findings: 2026-11-30 ingest shortfall

**Summary:** Cause found and checked against the numbers. `lib/parse.awk` rejects amounts written with thousands separators (e.g. `1,204.50`). On 2026-11-30 it dropped 9 such rows. They add up to **19522.25**, which is exactly the gap: 1482913.27 − 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk`: strip the commas from the amount before the number check.

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` — this pattern does not allow `,`, so amounts like `1,204.50` are dropped with a warning (`lib/parse.awk:15`).
2. The log has 9 such drops. Examples:
   - `logs/ingest-2026-11-30.log:166` — `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322` — `... row=40 dropped: amount "2,310.00" is not a number`
   - The others are at lines 611 (`1,050.75`), 754 (`3,999.99`), 1025 (`1,120.00`), 1203 (`1,486.20`), 1463 (`5,000.00`), 1605 (`1,333.33`) and 1786 (`2,017.48`).
   - Sum: 1204.50+2310.00+1050.75+3999.99+1120.00+1486.20+5000.00+1333.33+2017.48 = **19522.25**, the whole gap.
3. Other drops in the log are probably correct and do not affect the gap:
   - 374 `dedupe ... duplicate id` (mirror re-sends; `lib/dedupe.awk:5`)
   - 29 `bad date ""` and 7 `empty id`
   Because the comma rows explain the whole gap, these must all be rows the bank does not count either.
4. Fields are split on `;` (`lib/parse.awk:2` `BEGIN { FS = ";"; OFS = ";" }`), so a comma inside the amount does not break the field split. Only the number check rejects it.
5. `lib/sum.awk:4` `  total += $3` — if commas were passed through without being removed, awk would read `1,204.50` as 1. So the commas must be removed, not just allowed by the pattern.

## Hypotheses
- Proven by the arithmetic above. A proposed fix in `lib/parse.awk`: after the trim on line 5, add `gsub(/,/, "", amount)`. Removing only the commas between digit groups (`^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`) would be stricter.
- To test it: put a CSV in a temp folder with a header row and rows such as `1;2026-11-30;X;1,204.50` and `2;2026-11-30;Y;10.00`. Then run `sh bin/ingest.sh <dir> <outdir>` and expect `total 1214.50` and `records 2`.

## Open questions
- Do any batches use other formats, such as `1.204,50` (European style) or currency symbols? None appear in this log.
- `row=` in the parse warnings is NR over the combined stream of all batches (`cat *.csv`), not the row within one batch. It is misleading but does not affect the total.

## Where to look first
- `lib/parse.awk` (lines 4–17): the fix goes here.
- `lib/sum.awk`: confirms the amounts must be plain numbers by the time they reach it.

## Not examined
- I did not run the pipeline: the batch files are gone and there is no test data or repro script in the repo.
- I did not check each bad-date or empty-id drop one by one. The arithmetic shows they are not part of the gap.
- I skipped the mirror, cache and gc log lines; they are unrelated.
