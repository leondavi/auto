# Findings

**Summary:** The cause is not rounding. `day_window` looks up the store's UTC offset but never uses it, so every store's "day" is the UTC day. For Sydney (+11h) that window covers 11:00 on the 3rd to 11:00 on the 4th, local time. Most of the 3rd's trading is cut off and part of the 4th is counted. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` reads the offset. Then `lib/window.sh:6` `  start=$2` and `lib/window.sh:7` `  end=$(( $2 + 86400 ))` ignore it.
2. `data/stores.tsv:1` `SYD	39600` (+11h). `data/stores.tsv:3` `NYC	-18000`, so NYC is wrong too, shifted the other way. LON (0) is the only store that is correct.
3. `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The start, 1796256000, is 2026-12-03 00:00 UTC, which is the raw UTC midnight. `logs/report.log:1214` `1796258697 INFO  report  SYD rows=48 total=141236.17`
4. `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring: float drift is far below a cent at these sizes and can't explain a total that is "far below".

## Hypotheses
- The fix is `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. For SYD that gives 1796216400 to 1796302800. To test it, run `sh bin/report.sh SYD 1796256000` before and after the change; the row count and total should rise toward what the till shows.

## Open questions
- Is a fixed offset good enough across DST changes? Sydney is on DST (+11) in December. The stores table holds one static offset per store, so days near a DST change could be 23h or 25h long.
- I had no till figures, so I couldn't check the corrected total against them.

## Where to look first
- `lib/window.sh`: the bug.
- `bin/report.sh:9-12`: the caller. The window is half-open, [start, end).

## Not examined
- I did not read most of `logs/report.log` (139 KB) or `data/sales.tsv`, and I did not run the report.
