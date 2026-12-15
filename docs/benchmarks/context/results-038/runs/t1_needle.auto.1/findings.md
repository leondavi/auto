# Findings

**Summary:** Cause found and confirmed by arithmetic. `lib/parse.awk` throws away rows whose amount has a thousands separator (e.g. `1,204.50`). That night it dropped 9 such rows, and they add up to 19522.25. That is exactly the gap: 1482913.27 − 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk`: remove commas from `amount` before the number check.

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` — this pattern does not allow commas, so such rows are dropped at `lib/parse.awk:15`: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`.
2. The log has exactly 9 "is not a number" drops, and every one is a comma-grouped amount:
   - `logs/ingest-2026-11-30.log`: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number` (02:04:40)
   - the other 8: `"2,310.00"` (02:08:42), `"1,050.75"` (02:15:51), `"3,999.99"` (02:19:17), `"1,120.00"` (02:26:30), `"1,486.20"` (02:31:12), `"5,000.00"` (02:37:45), `"1,333.33"` (02:41:30), `"2,017.48"` (02:46:45).
   - Together they come to 19522.25, which equals the reported gap to the cent.
3. Other drops in the log: 29 "bad date", 7 "empty id", 374 dedupe "duplicate id". Duplicates are expected, because the bank's mirror re-sends rows (`README.md:8-10`). Bad-date and empty-id rows are not needed to explain the gap, since the comma rows account for all of it.
4. `lib/sum.awk:4` — `  total += $3` — awk would read `1,204.50` as 1, so stripping commas in parse.awk (not just loosening the regex) is required.

## Fix (for next agent)
In `lib/parse.awk`, after the trim on line 5, add `gsub(/,/, "", amount)`. Optionally make the pattern stricter so it only allows commas in proper thousands groups, e.g. `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$|^-?[0-9]+(\.[0-9]+)?$`, and check it before stripping. The output `id;date;amount` then holds a plain number.

## Hypotheses
None open; the arithmetic match makes this effectively proven.

## Open questions
- Does the bank ever send amounts with a decimal comma (e.g. `1.204,50`)? Nothing like that appears in this log.
- Minor: `NR` in parse.awk counts rows across the whole concatenated stream, not per batch, so the "row=" numbers in the log are misleading. This is unrelated to the total.

## Where to look first
`lib/parse.awk` (the cause and the place to fix). `lib/sum.awk` only adds up `$3`.

## Not examined
I did not reconstruct the batch files (they were deleted). There is no repro script or test in the repo. I did not check bad-date and empty-id rows one by one, because the comma rows fully explain the gap.
