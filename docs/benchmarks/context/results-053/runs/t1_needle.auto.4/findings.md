# Findings

**Summary:** Proven cause: `lib/parse.awk` drops amounts that have a thousands separator (e.g. `1,204.50`). The 9 dropped amounts add up to 19522.25. That is exactly the gap (1482913.27 − 1463391.02). Fix it in `lib/parse.awk`: remove the commas from `amount` before the number check.

## Observations
1. `lib/parse.awk:14` `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` The regex rejects commas, and the row is then dropped (line 15–16).
2. The log has exactly 9 lines saying "is not a number", and every one is a comma-grouped amount:
   - `logs/ingest-2026-11-30.log:166` `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - :322 `"2,310.00"`, :611 `"1,050.75"`, :754 `"3,999.99"`, :1025 `"1,120.00"`, :1203 `"1,486.20"`, :1463 `"5,000.00"`, :1605 `"1,333.33"`, :1786 `"2,017.48"`
   - Sum = 19522.25 = the reported gap, to the cent.
3. The other WARN lines in the log are 7 empty id, 29 bad date, 374 duplicate id (dedupe.awk) and 49 `mirror timeout ... retrying`. These look legitimate and are not needed to explain the gap.
4. `lib/sum.awk:4` `  total += $3`: awk would read "1,204.50" as 1, so the commas must be removed in parse.awk. Simply loosening the regex would not be enough.

## Suggested fix
In `lib/parse.awk`, right after line 5, add `gsub(/,/, "", amount)`. Optionally limit this to well-formed grouping such as `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`. FS is `;`, so commas inside a field are safe. Line 18 then prints the cleaned amount.

## Hypotheses
None open; the cause is proven by the exact sum.

## Open questions
- The batch CSVs are gone, so the fix cannot be checked against the real data. Test it with a small synthetic batch dir: `sh bin/ingest.sh <dir> <outdir>`, including a row like `x1;2026-11-30;Foo;1,204.50`.
- I did not check whether the 29 bad-date rows should have been counted. The bank total already matches without them.

## Where to look first
- `lib/parse.awk` (the fix goes here)
- `lib/sum.awk` (shows that comma amounts would be summed wrongly if passed through as they are)

## Not examined
README.md; the duplicate and bad-date rows in detail (the gap is fully explained without them).
