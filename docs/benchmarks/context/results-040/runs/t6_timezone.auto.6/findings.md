# Findings

**Summary:** The store's timezone offset is never applied. `day_window` reads the offset from stores.tsv but returns the UTC day [00:00 UTC, +24h). For SYD (+11h) that window covers 11:00 local on the 3rd to 11:00 on the 4th, so the morning of the 3rd is lost. NYC is shifted the other way, and only LON (offset 0) is correct. Rounding is not the cause.

## Observations
- `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`: the offset is read here...
- `lib/window.sh:6-7` `  start=$2` / `  end=$(( $2 + 86400 ))`: ...and never used after that.
- `data/stores.tsv:1` `SYD	39600`; `:3` `NYC	-18000`; `:2` `LON	0`.
- `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. Here start is the UTC midnight of 2026-12-03, not the local midnight.
- `logs/report.log:1654`: NYC has the same unshifted window (`start=1796256000`) with `tz_offset=-18000`.
- `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring. Float error on about 48 rows is far below a cent, while the reported shortfall is large.

## Hypotheses (high confidence)
- Fix in `lib/window.sh`: `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. Local midnight in UTC is the UTC midnight minus the offset.
- To test: run `sh bin/report.sh SYD 1796256000`. The window should become 1796216400..1796302800, and the total should match the till.

## Open questions
- Whether DST should be handled: stores.tsv has fixed offsets, and the Sydney value is the summer offset. A day containing a DST change is not 86400 s.
- Whether a missing store should silently default to offset 0 (`window.sh:5`).

## Where to look first
- `lib/window.sh`: this is where the fix goes.
- `bin/report.sh:12`: the filter is half-open [a,b), which is fine.

## Not examined
- data/sales.tsv and most of report.log (only the window and SYD lines were checked). The fix has not been run.
