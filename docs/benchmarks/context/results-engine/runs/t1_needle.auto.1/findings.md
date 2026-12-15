# Findings: 2026-11-30 ledger shortfall

- **Summary:** The cause is proven. `lib/parse.awk` drops rows whose amount has a thousands separator (for example `1,204.50`), because its number regex doesn't allow commas. The 9 rows dropped this way add up to exactly 19522.25, which is the gap (1482913.27 − 1463391.02). The fix belongs in `lib/parse.awk`: remove the commas from `amount` before the number check.

## Observations
1. `lib/parse.awk:14` is the validation that rejects these rows:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   `lib/parse.awk:5` trims only whitespace:
   `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`
2. The log has exactly 9 "not a number" drops, and every one has a comma as a thousands separator:
   - `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322`: `... row=40 dropped: amount "2,310.00" is not a number`
   - `:611`: `... row=64 dropped: amount "1,050.75" is not a number`
   - `:754`: `... row=80 dropped: amount "3,999.99" is not a number`
   - `:1025`: `... row=92 dropped: amount "1,120.00" is not a number`
   - `:1203`: `... row=101 dropped: amount "1,486.20" is not a number`
   - `:1463`: `... row=104 dropped: amount "5,000.00" is not a number`
   - `:1605`: `... row=55 dropped: amount "1,333.33" is not a number`
   - `:1786`: `... row=78 dropped: amount "2,017.48" is not a number`
   Once the commas are removed these add up to **19522.25**, the exact gap. I checked this with awk over the log.
3. The other drops in the log look legitimate:
   - 374 × `WARN dedupe id=TX-… dropped: duplicate id`. The README says the mirror re-sends rows and ids are unique.
   - 29 × `bad date ""` and 7 × `empty id`.
   - The noise lines (mirror timeouts, upload HTTP errors, cache evictions) have nothing to do with the total.

## Fix (for the next agent)
In `lib/parse.awk`, after line 5, add something like `gsub(/,/, "", amount)` so that `1,204.50` becomes `1204.50`. Then the regex at line 14 accepts it, and line 18 prints the cleaned amount, so `sum.awk` adds it up correctly. Optionally, accept only valid grouping, e.g. `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$` before stripping, so input like `1,2,3` is still rejected.
- Separator: `FS=";"`, so commas don't break the fields.
- Test idea: make a temporary batch directory with a header plus rows `TX-1;2026-11-30;x;1,204.50` and `TX-2;2026-11-30;y;10.00`. Run `sh bin/ingest.sh <dir> <outdir>` and expect `total 1214.50` and `records 2`.

## Hypotheses
None left open. The cause matches the gap to the cent.

## Open questions
- Can amounts use other formats, such as a comma decimal (`1.204,50`) or a currency symbol? Nothing like that shows up in this log.
- The `row=` numbers in parse warnings are low, around 40–104. That suggests NR is counted per batch or per piece rather than across the whole `cat` stream. It isn't relevant to the total.

## Where to look first
- `lib/parse.awk`: the only place that needs to change.
- `lib/sum.awk`: `total += $3`. Awk would silently read `1,204.50` as 1, so the commas must be stripped in parse, not left for sum to handle.

## Not examined
- The non-parse log noise (timeouts, uploads, cache), beyond counting it. It doesn't affect rows.
- I didn't check the dedupe drops one by one against the batch data, because the batch files are gone. The amount gap is fully explained without them.
