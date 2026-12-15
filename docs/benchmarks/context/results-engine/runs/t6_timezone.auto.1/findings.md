# Findings

**Summary:** The cause is a time-zone bug, not rounding. `day_window` reads the store's UTC offset and then ignores it, so every store's "day" is the UTC day. This is wrong for SYD (+11h) and NYC (-5h). LON (offset 0) is correct. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is read, but `lib/window.sh:6-7` never use it:
   `  start=$2`
   `  end=$(( $2 + 86400 ))`
2. `README.md:4` `A store's day runs from its local midnight to the next one; `data/stores.tsv` has each` states the intended behaviour.
3. `data/stores.tsv:1` `SYD	39600`, `data/stores.tsv:3` `NYC	-18000`.
4. The log shows the window equals the UTC day even though tz_offset is known: `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. Here 1796256000 is 2026-12-03 00:00 UTC, which is 11:00 local time in Sydney.
5. I checked this against `data/sales.tsv` for SYD on 1796256000 using awk:
   - UTC window: 48 rows, 2106.81
   - local window [day-39600, day-39600+86400): 48 rows, 2192.90

   The local window gives a different total. The local data does not reproduce the log's `total=141236.17` (`logs/report.log:1214`), so the log came from a different or larger dataset.
6. The "float drift" WARNs (for example `logs/report.log:13` `... WARN  sum     float drift 0.000477 in partial (rounded at end)`) are below 0.001. That is a red herring for a total that is "far below". `lib/sum.sh:2` has a TODO about rounding. Summing with `%.2f` once at the end is fine at this scale.

## Fix
Local midnight in UTC is `utc_midnight - offset`. In `lib/window.sh`, set `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. Optionally echo the offset to stderr, as the log format shows `tz_offset=`. `bin/report.sh` doesn't need to change.

## Hypotheses
- If the next agent wants exact cents, it could switch `sum.sh` to integer-cent summing. This is not needed for the reported bug.

## Open questions
- I couldn't account for the log's total (141236.17) with the repo data.
- DST: the offsets are fixed numbers. Sydney is on AEDT (+11) in December, so 39600 is correct for this date, but it won't hold year-round. That is out of scope unless asked.

## Where to look first
`lib/window.sh` (the bug), then `bin/report.sh` to verify with `sh bin/report.sh SYD 1796256000`, which should print 2192.90.

## Not examined
I did not read all of the log (2403 lines) or check NYC/LON numbers individually. The same logic applies to them.
