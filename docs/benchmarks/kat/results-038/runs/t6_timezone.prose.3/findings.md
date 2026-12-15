# Findings: wrong daily totals for offset stores (SYD)

**Summary:** The main bug is that the day window ignores each store's UTC offset. `day_window` in `lib/window.sh` computes the window as plain UTC midnight to UTC midnight + 86400 for every store, so Sydney (+39600 s) is summed over the wrong 24 hours. The `offset` value is read from `stores.tsv` and then never used. Rounding (float summation in `lib/sum.sh`) is a secondary, smaller issue and is flagged in the log as drift, not as the cause of a large gap.

## Observations

1. **The offset is read but never applied.** `lib/window.sh:4-8`:
   - `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `: "${offset:=0}"`
   - `start=$2`
   - `end=$(( $2 + 86400 ))`

   `offset` is never referenced after it is set. `start` should be the store's local midnight in UTC epoch seconds, i.e. `$2 - offset`, and `end` should be `start + 86400`.

2. **Sydney's window is UTC midnight, not local midnight.** `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   - 1796256000 is 2026-12-03 00:00 UTC. Sydney is UTC+11, so its local day 2026-12-03 starts at 2026-12-02 13:00 UTC = 1796216400.
   - The correct window is [1796216400, 1796302800). The logged window [1796256000, 1796342400) is shifted 39600 s (11 h) late. It drops about 11 h of the true Sydney day at the start and picks up about 11 h of the next day at the end.
   - The same log line shows `tz_offset=39600`, so the offset was available to the code that wrote that line.

3. **Log line for the bad total.** `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`. This is the number finance compares against the till. It is computed over the wrong window.

4. **Current `bin/report.sh` does not log `tz_offset`.** `bin/report.sh:11`: `echo "window store=$store start=$start end=$end" >&2`. The log line at 1212 includes `tz_offset=39600`, which this file does not produce. The log was written by a different version of the script, or of the logging call. See Open questions.

5. **Rounding: float sum, rounded once at the end.** `lib/sum.sh:2-4`:
   - `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   - `awk '{ s += $1 } END { printf "%.2f\n", s }'`

   The log has warnings such as `logs/report.log:13`: `WARN  sum     float drift 0.000477 in partial (rounded at end)`. The drift is sub-cent per partial, so it is unlikely to explain a gap of hours of sales. It is still worth fixing (sum integer cents, or use a decimal-safe approach) so totals are exact.

6. **Data layout.** `data/stores.tsv` is `<store> <offset-seconds>` with positive = east of UTC: `SYD 39600`, `LON 0`, `NYC -18000`. `data/sales.tsv` is `<unix-seconds> <store> <amount>`. `bin/report.sh:12` filters on `$2 == s && $1 >= a && $1 < b`, which is correct once `a` and `b` are right.

## Hypotheses

- **H1 (main, strong):** Fixing `lib/window.sh` so that `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))` (with `offset` read as an integer) gives the correct local-day window for every store. Expected: SYD window becomes [1796216400, 1796302800), and LON (offset 0) and NYC (offset -18000, so window becomes [1796274000, 1796360400)) are unchanged in meaning.
  - Test: `sh bin/report.sh SYD 1796256000` before and after. The window line should change from `start=1796256000` to `start=1796216400`. Then check that the total changes to the sum of sales with timestamps in [1796216400, 1796302800). A manual `awk` over `data/sales.tsv` with those bounds should match `bin/report.sh` output.
  - Note: `sales.tsv` has SYD rows near 1796342192 (outside both windows) and 1796302661 (LON) etc. Use the awk check to confirm the new total before trusting it.

- **H2 (secondary):** Float summation contributes small drift. Test: compare the `awk` float total with an integer-cents sum (`round($3*100)` summed as integer, then divided by 100) over the same window. Expect a difference of at most a few cents.

## Open questions

- Which version of the report code produced `logs/report.log`? The `tz_offset=` field at line 1212 and 1654 is not emitted by the current `bin/report.sh`. If the log came from a different script, its totals may also differ from the current code's output. The next agent should re-run `sh bin/report.sh SYD 1796256000` (and NYC, LON) to confirm current behaviour instead of trusting the log.
- Is the `<utc-midnight-epoch>` argument meant to be the store's UTC midnight of the calendar date (as the comment on `bin/report.sh:2` says), or the store's local date? The README says "A store's day runs from its local midnight to the next one", which supports the fix of subtracting the offset from the UTC midnight passed in. This should be confirmed with the caller.
- Whether finance wants per-cent rounding or exact integer cents is not stated.

## Where to look first

- `lib/window.sh` (lines 4-8): the offset is computed and discarded. This is the core bug.
- `bin/report.sh` (lines 7-12): calls `day_window` and filters sales. The filter is correct; it depends entirely on the window.
- `logs/report.log` lines 1212-1214: the Sydney window and total as reported.
- `lib/sum.sh` (lines 2-4): the rounding TODO and float sum.
- `README.md` (lines 3-5): the stated definition of a store's day.

## Not examined

- `.git` history: only one commit (`89a5397 task t6_timezone`) was present, so there was no earlier version to diff against. I did not run `git log -p`.
- The full `logs/report.log` (139 KB): I searched for `window`, `SYD` and the relevant epoch values, and read only the first 30 lines. I did not check whether other stores or days show the same shift.
- `data/sales.tsv` beyond the first 40 rows: I did not compute totals by hand or check for duplicate, out-of-order, or malformed rows.
- I did not run `bin/report.sh`, because the instructions limit shell use to allowed commands and I did not need to. The window arithmetic above was done by hand (2026-12-03 00:00 UTC = 1796256000, computed from 2026-01-01 = 1767225600 plus 336 days).
