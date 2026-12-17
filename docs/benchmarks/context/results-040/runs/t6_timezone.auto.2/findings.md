# Findings

**Summary:** The cause is the store's timezone, not rounding. `day_window` reads each store's UTC offset but never uses it, so every store's day is counted as the UTC day. For SYD (+11h), the report counts 11:00 on the 3rd to 11:00 on the 4th, local time. The fix belongs in `lib/window.sh`.

## Observations
- `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`: the offset is looked up...
- `lib/window.sh:6` `  start=$2` and `lib/window.sh:7` `  end=$(( $2 + 86400 ))`: ...but never applied.
- `data/stores.tsv:1` `SYD	39600` (+11h). `data/stores.tsv:3` `NYC	-18000` is also wrong today. LON (0) is unaffected.
- `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`: the window is exactly the UTC day (1796256000 = 2026-12-03T00:00Z), although the offset is known.
- `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` Float summing can only be off by a cent or so. It cannot explain a "far below" total, so it is a red herring.

## Fix
In `day_window`: `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. The local midnight of a day is the UTC midnight minus the offset. Check: SYD 2026-12-03 local 00:00 = 2026-12-02T13:00Z = 1796256000-39600.

## Hypotheses / how to test
- Run `sh bin/report.sh SYD 1796256000` before and after the fix and compare the totals. I did not run it.
- Optional: make the sum exact by summing integer cents in awk. This is a minor improvement only.

## Open questions
- Are offsets fixed, or should they follow DST? Sydney is on DST (+11) in December. The fixed table value matches that, but a fixed offset would be wrong in winter.
- The log line shows `tz_offset=`, which the current `bin/report.sh:11` does not print. The log may come from a slightly different version.

## Not examined
- I did not read the whole of `logs/report.log` (only SYD lines) or `data/sales.tsv`, and I did not run the script.
