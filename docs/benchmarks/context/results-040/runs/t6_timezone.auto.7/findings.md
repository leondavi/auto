# Findings

- **Summary:** The cause is the timezone, not rounding. `day_window` reads each store's UTC offset and then never uses it, so every store's day runs from UTC midnight to UTC midnight. For SYD (+11h) that window covers 11:00 on the 3rd to 11:00 on the 4th, local time. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4`: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is read here, but lines 6–7 ignore it:
   - `lib/window.sh:6`: `  start=$2`
   - `lib/window.sh:7`: `  end=$(( $2 + 86400 ))`
2. `data/stores.tsv:1`: `SYD	39600` (+11h). `data/stores.tsv:3`: `NYC	-18000` (-5h). `data/stores.tsv:2`: `LON	0`. LON is the only store that is correct today.
3. `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. 1796256000 is 2026-12-03 00:00 UTC, which confirms the window is not shifted even though the log shows the offset was known.
4. `lib/sum.sh:2`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring. Float error at cent level cannot explain a total that is "far below".

## Hypotheses
- Fix: a local midnight is at UTC midnight minus the offset. So in `day_window` use `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. For SYD on 2026-12-03 that gives start=1796216400 and end=1796302800.
- Test: run `sh bin/report.sh SYD 1796256000` before and after the fix, and compare the result with an awk sum of `data/sales.tsv` (columns: epoch, store, amount) over the corrected window. Also check NYC, whose window should move later (start = midnight + 18000).

## Open questions
- I did not check whether the stores have DST. `stores.tsv` holds one fixed offset per store (Sydney is +11 in December, which is consistent with that).
- I did not verify sum precision. If exact cents matter, summing integer cents would be safer, but that is a separate issue from the reported one.

## Where to look first
- `lib/window.sh`: the bug.
- `bin/report.sh:9-12`: the caller, which uses `[start, end)`.

## Not examined
- I did not read the rest of `logs/report.log` (139 KB) or `data/sales.tsv`. I did not run the report.
