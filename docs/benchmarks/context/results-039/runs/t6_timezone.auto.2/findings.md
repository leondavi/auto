# Findings

**Summary:** The cause is the time zone, not rounding. `day_window` reads each store's UTC offset and then never uses it, so every store's "day" is the UTC day. For SYD (+11h) that window covers 11:00 on the 3rd to 11:00 on the 4th, local time. So it misses the 3rd's morning trade and counts part of the 4th instead. NYC (-5h) is shifted the other way. LON (offset 0) is correct.

## Observations
- `lib/window.sh:4` reads the offset, `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`, but it is never used after that:
  - `lib/window.sh:6` `start=$2`
  - `lib/window.sh:7` `end=$(( $2 + 86400 ))`
- `data/stores.tsv:1` `SYD	39600` (+11h, AEDT), `:3` `NYC	-18000`, `:2` `LON	0`.
- `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. 1796256000 is 2026-12-03 00:00 UTC, which is 11:00 local in Sydney, so the window is the UTC day.
- `lib/sum.sh:2` has a TODO about float rounding (`awk adds floats and %.2f rounds once at the end`). That only moves totals by cents at most. It cannot make a total "far below" the till, so it is a red herring.

## Hypotheses (high confidence)
The fix belongs in `day_window`: the local day starts at UTC midnight minus the offset. Use `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. For SYD on 2026-12-03 that gives start=1796216400.
- Test: `sh bin/report.sh SYD 1796256000` before and after the change, and compare with an awk sum over `data/sales.tsv` (columns: epoch, store, amount) for the range [1796216400, 1796302800).
- Also check that NYC moves the other way (start = midnight + 18000) and that LON is unchanged.

## Open questions
- The offsets are fixed numbers, so DST is not handled. Sydney is +10 in winter and NYC is -4 in summer. Results are fine for December dates but wrong for others. A real fix might need tz names. That is a wider change and needs to be agreed with the user.
- I did not confirm the till's figure. The log has no till total.

## Where to look first
`lib/window.sh` (this is the bug). `bin/report.sh:9-12` uses the window.

## Not examined
Most of `logs/report.log`: I only looked at the SYD window line. I did not open `data/sales.tsv` (I only inferred its column layout from the awk in `bin/report.sh:12`). I did not run the scripts.
