# Findings

**Summary:** The cause is not rounding. `day_window` reads each store's UTC offset but never applies it, so every store's "day" is the UTC day. Non-UTC stores (SYD +11h, NYC -5h) get the wrong rows. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:5-8` — the offset is looked up and then ignored:
   - `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
   `$2` is the UTC midnight. The window is never shifted by `offset`.
2. `README.md` says "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." The code doesn't do that.
3. `data/stores.tsv` (tab-separated): `SYD 39600`, `LON 0`, `NYC -18000`. LON is unaffected because its offset is 0. That is why the bug shows up only for some stores.
4. `logs/report.log:1212` — `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The window starts at the UTC midnight, even though the offset logged beside it is 39600. NYC (line 1654) has the same problem with `tz_offset=-18000`.
5. I ran the report and checked it by hand with awk:
   - `sh bin/report.sh SYD 1796256000` prints `SYD 2106.81`. The window is the UTC day.
   - Shifting the window by the offset gives start = 1796256000 - 39600 = 1796216400, end = start + 86400. That gives 48 rows and 2192.9 for SYD on 2026-12-03.
   - The difference is about 86, so the missing rows are the ones falling in the first 11 hours of the Sydney day. These are the evening sales of 12-02 UTC.
   - 1796256000 is 2026-12-03 00:00 UTC.
6. `lib/sum.sh:1-5` — the `TODO(finance): check rounding` comment sits above a plain awk sum with one `%.2f` at the end. Float drift is about 0.0005 per the WARN lines in the log, which is a cent at most. This is a red herring and cannot explain a gap of tens of dollars. I did not change or test it beyond reading it.
7. `bin/report.sh:11-13` takes `$start`/`$end` from `day_window` and filters with `$1 >= a && $1 < b` on the store column. That logic is correct, assuming the window is right.

## Hypotheses
- Fix: in `day_window`, set `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. Local midnight in UTC terms is UTC midnight minus the offset. Sign check: SYD is +39600, so local midnight is 11h earlier in UTC. That matches observation 5.
- To test: `sh bin/report.sh SYD 1796256000` should then print `2192.90`, with the window logged as start=1796216400. LON should be unchanged. NYC's window should start at 1796256000+18000.
- DST is not an issue: offsets are fixed seconds. Sydney is on DST in December, and +39600 is AEDT, which is correct for that date. The stores file has one offset per store, with no DST handling. This is a limitation, not a bug for this date.

## Open questions
- The log says `SYD rows=48 total=141236.17` (line 1213). That total is far above the ~2.1k I get from the data. The log has many unrelated `sum partial=` lines with big values, and the log looks noisy or synthetic. I couldn't reconcile it with `data/sales.tsv`, which has 432 rows. I don't know whether the log came from a different dataset or something else. The row count of 48 matches the correctly shifted window (observation 5), but not the unshifted one. I did not count the rows in the unshifted window.
- The user says the till total is "far below" the report's total. The gap I found is about 4% (2106.81 against 2192.90). That is less dramatic than the report suggests. Whether this explains the till figure needs checking against the till's value, which I don't have.

## Where to look first
- `lib/window.sh` — the fix.
- `bin/report.sh` — only to confirm the caller needs no change. It uses the window as given.

## Not examined
- `lib/sum.sh` rounding beyond reading it. It is not the cause, and the drift is far too small.
- Most of `logs/report.log` (2403 lines, mostly etl/sum/render noise).
- Boundary cases such as a sale exactly at midnight. The `[start, end)` filter handles them.
- There are no tests or `repro.sh` in the repo.
