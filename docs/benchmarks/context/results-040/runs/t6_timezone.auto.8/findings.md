# Findings

**Summary:** The cause is not rounding. The store's day window ignores the store's UTC offset, so every store whose offset isn't zero (SYD +11h, NYC -5h) gets its sales summed over the UTC day instead of its local day. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` reads the offset: `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. But it never uses it:
   - `lib/window.sh:6` `start=$2`
   - `lib/window.sh:7` `end=$(( $2 + 86400 ))`
2. `data/stores.tsv:1` `SYD	39600`, `data/stores.tsv:3` `NYC	-18000`, `data/stores.tsv:2` `LON	0`. The offsets are in seconds east of UTC.
3. `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. 1796256000 is 2026-12-03 00:00 UTC, which is 11:00 local time in Sydney. So the window misses Sydney's first 11 hours and takes in 11 hours of 12-04 instead.
4. `logs/report.log:1214` `1796258697 INFO  report  SYD rows=48 total=141236.17`
5. `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring: rounding float sums of cents can't account for a large shortfall.

## Hypothesis
- The local midnight, as a UTC epoch, is `utc_midnight - offset`. The fix is `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. There is no DST data (the offsets are fixed), so 86400 seconds is fine.
- To test it, run `sh bin/report.sh SYD 1796256000`. Before the fix the window starts at 1796256000; after the fix it should start at 1796216400. Do the same for NYC, whose window should start at 1796274000. LON should stay the same.

## Open questions
- I don't know the till's expected total for SYD, so I couldn't check the corrected figure against it.
- The log line has `tz_offset=`, but the current `report.sh` doesn't print it. The log may come from a different version of the script.
- `report.sh` and `README.md` don't say whether the "day" argument means the UTC midnight of the local calendar date. I assumed it does.

## Where to look first
- `lib/window.sh`: the fix goes here.
- `bin/report.sh:12`: the filter `$1 >= a && $1 < b`, which is correct.

## Not examined
- I didn't look closely at `data/sales.tsv`, `README.md` or the rest of `report.log`. The cause is visible directly in the code and in the log line above.
