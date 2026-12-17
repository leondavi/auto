# Findings

**Summary:** Not a rounding bug. `day_window` reads each store's UTC offset but never applies it, so every store is summed over the UTC day rather than its local day. SYD (+11h) loses 11h of its own day and picks up 11h of the next day. NYC (-5h) is also wrong. LON (offset 0) is the only store that comes out right.

## Observations
- `lib/window.sh:4` reads the offset: `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. Nothing uses it afterwards:
  - `lib/window.sh:6` `start=$2`
  - `lib/window.sh:7` `end=$(( $2 + 86400 ))`
- `data/stores.tsv:1` `SYD	39600`, `data/stores.tsv:3` `NYC	-18000`. Offsets are in seconds east of UTC.
- `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The window is the UTC midnight of 2026-12-03, not shifted.
- `logs/report.log:1654` `... window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`. NYC gets the same UTC window as SYD, so the offset is ignored for every store.
- `logs/report.log:1214` `SYD rows=48 total=141236.17`
- `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring: float error is sub-cent and cannot make the total "far below" the till.

## Hypotheses
- The fix belongs in `lib/window.sh`: `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`. For SYD, local midnight on 2026-12-03 is 1796256000 - 39600 = 1796216400. This assumes a fixed offset. If DST matters (SYD is +11 in December, +10 in winter), the offset table is a simplification. To test, compare SYD's total over the corrected window with the till figure, if you have one.

## Open questions
- I don't have the till figure, so I could not check the corrected total against it. I did not run `bin/report.sh`.
- `report.log` prints `tz_offset=`, but `bin/report.sh:11` doesn't print it. The log may come from a different version of the script.

## Where to look first
- `lib/window.sh` (the bug), then `bin/report.sh:9-12` (where the window is used, with a half-open `[start, end)` filter).

## Not examined
- Most of `report.log` (139 KB). I only searched the window and SYD lines.
- `data/sales.tsv`.
- The rounding in `sum.sh`. It could be made exact by summing integer cents, but that is not the reported problem.
