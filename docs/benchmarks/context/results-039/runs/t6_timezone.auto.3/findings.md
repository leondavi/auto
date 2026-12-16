# Findings

**Summary:** The cause is the time zone, not rounding. `day_window` reads each store's UTC offset and then never uses it, so every store's "day" is the UTC day. For SYD (+11h) that day ends 11 hours early in local time. The fix belongs in `lib/window.sh`.

## Observations
- `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`: the offset is read.
- `lib/window.sh:6-7` `  start=$2` / `  end=$(( $2 + 86400 ))`: the offset is ignored.
- `data/stores.tsv:1` `SYD	39600`. Also `NYC	-18000` (line 3) and `LON	0` (line 2). NYC is wrong in the same way, and only LON is right.
- `logs/report.log:1212` `window store=SYD start=1796256000 end=1796342400 tz_offset=39600`: the window is the UTC midnight, even though the offset is known.
- Local check: `sh bin/report.sh SYD 1796256000` gives `SYD 2106.81` (UTC window). The local-day window [1796256000-39600, +86400) = [1796216400, 1796302800) gives 48 rows, 2192.90 (computed with awk on data/sales.tsv). The log's production figure (`SYD rows=48 total=141236.17`, line 1214) comes from different data than the repo's sales.tsv.
- `lib/sum.sh:2`: the TODO about float rounding is a red herring. With 2-decimal amounts, summing as floats and rounding once with %.2f cannot explain a large shortfall.

## Fix
In `day_window`: `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`. A local midnight is the UTC midnight of that date minus the offset. Verify that SYD 1796256000 gives 2192.90 and that LON is unchanged.

## Open questions
- DST: the offsets are fixed numbers, and +11 is Sydney's summer offset (AEDT). That is right for December, but a fixed offset would be wrong in other seasons. Changing that is out of scope unless asked.

## Not examined
- I did not read the rest of report.log beyond the SYD and NYC window lines.
