# Findings

**Summary:** Cause proven. `lib/parse.awk` drops rows whose amount has a thousands separator (e.g. `1,204.50`). The 9 rows dropped this way on 2026-11-30 add up to exactly 19522.25, which is the whole gap (1482913.27 − 1463391.02 = 19522.25). The fix belongs in `lib/parse.awk`: remove commas from `amount` before the numeric check.

## Observations
- `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` rejects any amount that contains `,`.
- `lib/parse.awk:15`: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
- The log has 9 such drops, e.g. `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`. The others are at lines 322, 611, 754, 1025, 1203, 1463, 1605 and 1786, with amounts 2,310.00, 1,050.75, 3,999.99, 1,120.00, 1,486.20, 5,000.00, 1,333.33 and 2,017.48. With commas removed they sum to 19522.25 (computed with awk over the log).
- Other drops are probably legitimate, and the numbers already close the gap without them: 29 "bad date \"\"" (empty date) drops and 374 "duplicate id" drops (dedupe). I saw ERROR lines for cache, upload and mirror, but they do not touch the data path.
- Pipeline (`bin/ingest.sh:11-15`): clean.awk → parse.awk → dedupe.awk → sum.awk.

## Fix
In `lib/parse.awk`, after line 5, add `gsub(/,/, "", amount)` before the regex check. This runs before `print id, date, amount` (line 18), so sum.awk receives plain numbers. You could also leave the regex strict and only strip `,` that sits between digit groups.

## Open questions
- Can batches use a European format (`1.204,50`)? None appear in this log.

## Not examined
- I did not read `lib/dedupe.awk` or `lib/sum.awk` closely. The gap is fully explained without them.
- No batch files exist, so I could not do an end-to-end rerun.
