# Findings

- **Summary:** The cause is a timezone bug, not rounding. `day_window` reads the store's UTC offset and never uses it, so every store's "day" is the UTC day. Fix it in `lib/window.sh`.

## Observations
- `lib/window.sh:4`: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is read (SYD = 39600).
- `lib/window.sh:6-7`: `  start=$2` and `  end=$(( $2 + 86400 ))`. `offset` is never used. The window is the UTC day, not the store's local day. README.md:3-4 says a store's day runs from local midnight to the next one.
- `bin/report.sh:9-12`: it takes the window from `day_window` and filters with `$2 == s && $1 >= a && $1 < b`. The filter is correct as long as the window is.
- `data/stores.tsv`: `SYD	39600`, `LON	0`, `NYC	-18000`. LON has offset 0, so it is unaffected. SYD (+11h) and NYC (-5h) get the wrong window.
- Reproduced with `sh bin/report.sh SYD 1796256000` (1796256000 is 2026-12-03 00:00 UTC). It prints `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`.
- With the local window [1796256000-39600, 1796342400-39600), a direct awk sum over `data/sales.tsv` gives 48 rows and **2192.90**. The current UTC window also has 48 rows, but a different set of rows and a total of 2106.81. The difference is 86.09.
- `lib/sum.sh:2-4`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` The log has `WARN sum float drift 0.000477 ...` lines (for example `logs/report.log:13`). The drift is about 0.0005, far too small to explain a gap of 86. It is a red herring.

## Hypotheses
- Proven for the offset: the correct window is `start = $2 - offset` and `end = start + 86400`. To test, run `sh bin/report.sh SYD 1796256000` after the fix. It should print 2192.90.
- Sign convention: offsets are seconds east of UTC (SYD +39600). Local midnight in UTC is therefore UTC midnight minus the offset. I checked this only for SYD.

## Open questions
- I did not hand-check NYC (-18000) or LON against any till figures. I have no till data.
- Whether the log shows other stores with wrong totals. The log is mostly etl and debug noise, and `grep Sydney` found nothing.
- DST: the offsets are fixed numbers in stores.tsv. Sydney is on daylight time in December (+11h), so 39600 is right for this date. The file cannot represent other dates. I don't think this is in scope.

## Where to look first
1. `lib/window.sh:6-7`: apply `offset`. The fix belongs here and nowhere else.
2. `bin/report.sh`: no change needed.

## Not examined
- `lib/sum.sh` beyond reading it. The rounding concern is negligible next to the window error.
- Most of `logs/report.log` (139 KB, mostly noise) and the git history.
- Rows in `data/sales.tsv` near day boundaries, and the data's timestamps and amounts for malformed rows.
