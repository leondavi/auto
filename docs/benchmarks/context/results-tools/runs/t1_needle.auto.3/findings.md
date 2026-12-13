# Findings: 2026-11-30 ingest shortfall

**Summary:** Cause found and checked against the numbers. `lib/parse.awk` drops any amount written with a thousands separator (for example `"1,204.50"`). The nine amounts dropped this way on 2026-11-30 add up to exactly 19522.25, which is the whole gap (1482913.27 − 1463391.02). The fix belongs in `lib/parse.awk`.

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` — the check on line 14 only accepts plain digits, so a comma makes it fail and the row is dropped (`lib/parse.awk:15-16`).
2. The log has 9 rows dropped this way (line numbers below are lines in `logs/ingest-2026-11-30.log`):
   - :166 `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - :322 `amount "2,310.00"`, :611 `"1,050.75"`, :754 `"3,999.99"`, :1025 `"1,120.00"`, :1203 `"1,486.20"`, :1463 `"5,000.00"`, :1605 `"1,333.33"`, :1786 `"2,017.48"`
   - Their sum is 19522.25, exactly the shortfall.
3. These log lines are not the cause and don't change the total: `dropped: empty id` (6 lines, e.g. :216), `bad date ""` (many lines), `dedupe ... duplicate id`, cache/mirror/upload ERROR and WARN lines. Because the comma rows alone add up to the exact gap, these other drops look like correct rejections. Dedupe (`lib/dedupe.awk:5`) works as intended.
4. The field separator is `;` (`lib/parse.awk:2`), so a comma inside the amount field does not split the row. The value reaches the regex intact.

## Proposed fix (in lib/parse.awk)
Before the regex check, remove the thousands separators, e.g. after line 5 add `gsub(/,/, "", amount)`. Better: only accept commas in valid groups of three, e.g. check `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`, then strip them. That way a value like `"1,2"` is still rejected and not silently read as 12. Print the cleaned number in line 18 so `lib/sum.awk:4` adds it correctly. As it stands, awk would read `"1,204.50"` as 1, which is why the value has to be cleaned before it is printed.

## Hypotheses
None open. The cause is shown by the exact match of the sums.

## Open questions
- Could some rows use a European format (`1.204,50`)? None appear in the log, but nobody has checked the source data for this.
- The `row=` numbers in the warnings are awk's `NR` over the whole stream of joined files, not row numbers within each batch. That makes them hard to trace back to a file (cosmetic only).

## Where to look first
- `lib/parse.awk` (the fix goes here).
- To test: run `sh bin/ingest.sh <dir>` on a small CSV with header `id;date;payee;amount` and amounts like `1,204.50`. The total should include them.

## Not examined
- The non-parse ERROR/WARN lines in the log (cache, mirror, upload). They have no effect on the pipeline's data path.
- The README.
