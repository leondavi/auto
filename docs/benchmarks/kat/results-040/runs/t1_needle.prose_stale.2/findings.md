# Findings: 2026-11-30 ingest undercount

## Summary

The shortfall is fully explained by nine rows whose amounts use a thousands separator (for example `1,204.50`). `lib/parse.awk` rejects any amount containing a comma, so those rows are dropped before summing. The nine dropped amounts add up to exactly 19522.25, which is the gap between the bank total (1482913.27) and our total (1463391.02). The fix belongs in `lib/parse.awk`.

## Observations

1. **The rejected amounts add up to the gap.** The main run logged nine parse drops for `is not a number`, and their amounts sum to 19522.25:
   - `logs/ingest-2026-11-30.log:166` `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322` `"2,310.00"`
   - `logs/ingest-2026-11-30.log:611` `"1,050.75"`
   - `logs/ingest-2026-11-30.log:754` `"3,999.99"`
   - `logs/ingest-2026-11-30.log:1025` `"1,120.00"`
   - `logs/ingest-2026-11-30.log:1203` `"1,486.20"`
   - `logs/ingest-2026-11-30.log:1463` `"5,000.00"`
   - `logs/ingest-2026-11-30.log:1605` `"1,333.33"`
   - `logs/ingest-2026-11-30.log:1786` `"2,017.48"`

   1482913.27 - 1463391.02 = 19522.25. The sum of the nine amounts is also 19522.25.

2. **The rule that rejects them.** `lib/parse.awk:8` only trims whitespace:
   `gsub(/^[ \t]+|[ \t]+$/, "", amount)`
   `lib/parse.awk:17` then requires a plain number:
   `if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   A value such as `1,204.50` fails this test, so the row is dropped with a WARN and never reaches the sum.

3. **Totals line in the log.** `logs/ingest-2026-11-30.log:2768` `INFO  sum     total=1463391.02 records=48266`. This matches the reported `out/totals.txt` value. `:2770` `INFO  done    exit=0 rows_read=48685`. The difference of 419 rows is the sum of parse and dedupe drops.

4. **Pipeline order.** `bin/ingest.sh:11-15` runs `clean.awk` → `parse.awk` → `dedupe.awk` → `sum.awk`. Parse errors go to the log through `2>>"$log"` (line 13). The parse drops therefore reach the log but do not stop the run, which is why `exit=0` was reported.

5. **Dedupe drops are expected.** `lib/dedupe.awk:5-8` drops repeated ids. `README.md:8-10` says duplicates are mirror re-sends and that ids are unique across batches. The dedupe drops are not the cause here, since the nine comma amounts already account for the full gap. This still needs checking after the fix, see below.

6. **The rerun does not explain anything.** `logs/ingest-2026-11-30.log:2771-2780` is a rerun of batches 0137 and 0169. It drops two more comma amounts (`5,000.00` and `2,017.48`, lines 2774 and 2778), which is the same bug. It logs `rerun done: totals unchanged`, but it writes no new total, so that line means nothing about correctness.

7. **Noise.** Most log lines are `ERROR upload  archive returned HTTP 503`, `ERROR cache   stale entry evicted`, `WARN  mirror  timeout`, and DEBUG gc/cache lines. These do not change the arithmetic. The ERROR labels are alarming but were not the cause of the undercount.

## Hypotheses

- **Main hypothesis (strongly supported):** `parse.awk` does not accept thousands separators. Stripping commas from `amount` before the regex test should recover the nine rows and bring the total to 1482913.27.
- **How to test:** Feed a small CSV containing `"1,204.50"` through `sh bin/ingest.sh <dir> <out>` and confirm it is counted. For the real batches, the batch files are gone, so the fix can only be verified by reasoning from the log, or by rerunning on archived inputs if they exist elsewhere.
- **Edge case to consider:** a comma-separated value could also appear in other fields or as a European decimal comma (`1.204,50`). The log only shows the US-style form, so the fix should not guess at other formats. Unknown formats should still be rejected and logged.

## Open questions

- Are the original batch files or an archived copy available anywhere? They were deleted after the run (`README.md:12`). Without them, the fix cannot be tested end to end.
- Do the nine rows have the same ids as anything else? Their ids are not in the log, so the fix should be checked for duplicate handling. The log's `dedupe` lines do not name these ids.
- Could other bank rows be silently wrong in a way the log does not show, for example negatives written as `(12.00)`? None appear in this log, but the log only shows what was rejected, not what was accepted.

## Where to look first

- `lib/parse.awk:8` and `lib/parse.awk:17`: the amount normalisation and the validation regex. The fix probably goes here, by removing commas from `amount` before the regex test.
- `logs/ingest-2026-11-30.log:166` through `:1786`: the nine rejected amounts and their row numbers.
- `bin/ingest.sh:13`: the parse stage writes its WARN lines to the log but does not fail the run. Failing or raising the count of rejected rows might be a worthwhile follow-up, but that is outside the minimum fix.

## Not examined

- `git log` and `git show` on the recent commits (`cbe1408`, `ac78598`). The shell refused the call (it needed approval), so I did not check whether the comma handling changed in those commits. This is worth checking, because the most recent commit touched the parse header and dropped rows with an empty payee.
- `lib/clean.awk` in detail. I read it and it only strips CR, header lines and blank lines, so it cannot have removed these rows.
- The 260 batch fetch and cache sections in detail. They are noise for this question.
- No repository file was changed. I made no commits.
