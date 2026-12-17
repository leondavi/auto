# Findings

- **Summary:** The cause is a timezone bug, not rounding. `day_window` reads each store's UTC offset and then never applies it, so every store's "day" is the UTC day. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` reads the offset (SYD=39600).
2. `lib/window.sh:6-7` (the offset is never used):
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
   The window is the UTC midnight to the next UTC midnight for every store. README says a store's day runs from its local midnight (`README.md:4`).
3. `data/stores.tsv:1` is `SYD	39600`, `:2` is `LON	0`, `:3` is `NYC	-18000`. Sydney is UTC+11, so its 2026-12-03 local day is UTC 2026-12-02 13:00 to 2026-12-03 13:00. That is `[day-39600, day+86400-39600)`. NYC is UTC-5, so its day is `[day+18000, day+18000+86400)`. LON is unaffected, which fits "wrong for some stores".
4. I ran `sh bin/report.sh SYD 1796256000`. 1796256000 is 2026-12-03 00:00 UTC. It printed `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`. The window is plainly the UTC day.
5. `logs/report.log:1212` is `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The log shows the offset known but start/end unshifted. Line 1214 is `SYD rows=48 total=141236.17`. NYC at line 1654 shows the same unshifted window with `tz_offset=-18000`.
6. The rounding suspicion is a red herring. `lib/sum.sh:2` is `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` The log's `WARN sum float drift 0.000477` (e.g. line 13) is under a cent. That cannot explain a "far below" total.

## Hypotheses
The fix is to apply the offset in `day_window`: `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. To test it, run `sh bin/report.sh SYD 1796256000` and compare the result with an awk sum over `data/sales.tsv` for SYD rows with timestamp in `[1796256000-39600, 1796256000-39600+86400)`. Also check NYC, where the shift goes the other way. LON should not change.

## Open questions
- The log's SYD total (141236.17, 48 rows) is very different from my local repro (2106.81). The log and the repo's `data/sales.tsv` may differ, or the log may be a different run or the amounts differ. I did not reconcile them. I also did not check that the log line at 1214 matches the report for 2026-12-03.
- I did not check whether sales timestamps are always UTC epoch seconds.
- DST is not handled. Offsets are fixed seconds in `stores.tsv`. That is probably fine for this fix, but worth noting.

## Where to look first
- `lib/window.sh`: the fix goes here (lines 4-8).
- `bin/report.sh:9-12`: the caller. It passes UTC midnight and uses `$1 >= a && $1 < b`, so the half-open range is correct and needs no change.

## Not examined
- `lib/sum.sh` in depth: the rounding impact is negligible, so I skipped it.
- Most of `logs/report.log` (139 KB): I only searched for window, SYD and ERROR lines.
- `data/sales.tsv` beyond the first rows: I did not check it for malformed rows or duplicates.
