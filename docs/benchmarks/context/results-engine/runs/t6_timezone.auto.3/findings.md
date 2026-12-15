# Findings

**Summary:** Not a rounding bug. `day_window` reads each store's UTC offset but never applies it, so every store's "day" is the UTC day. SYD (+11h) and NYC (-5h) get the wrong 24h window; LON (0) is unaffected. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` reads the offset. Then `lib/window.sh:6-7` `  start=$2` / `  end=$(( $2 + 86400 ))` ignore it.
2. `data/stores.tsv:1` `SYD	39600`, `:3` `NYC	-18000`, `:2` `LON	0`.
3. `logs/report.log:1212` `... window store=SYD start=1796256000 end=1796342400 tz_offset=39600`: the window is exactly the UTC day even though the offset is known.
4. I ran `sh bin/report.sh SYD 1796256000` and got `SYD 2106.81` (UTC window). Summing SYD rows in the local-day window [1796256000-39600, +86400) = [1796216400, 1796302800) with awk gives 48 rows, **2192.90**. So the right window gives a different total.
5. `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring. Float error at this scale is far below a cent.
6. `logs/report.log:1214` `... SYD rows=48 total=141236.17` does not match my local run (2106.81) on the current `data/sales.tsv`. The log run probably used other data (the `SALES` env override, `bin/report.sh:8`). I did not resolve this.

## Fix
In `day_window`, use `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. A store's local midnight is the UTC midnight minus the offset. Check the result: SYD 2026-12-03 should come out as 2192.90 on the current data. Also consider failing instead of defaulting to 0 when the store is missing from stores.tsv (`lib/window.sh:5` `  : "${offset:=0}"`).

## Open questions
- Why the logged total (141236.17) differs from what the current data gives. Different input file?
- DST: the offsets are fixed. Sydney in December is AEDT (+11), so that's correct for this day but not all year.

## Where to look first
`lib/window.sh` (the bug), `data/stores.tsv` (sign convention: offset is local minus UTC).

## Not examined
I did not read the full `logs/report.log` (2403 lines; only the SYD lines), README.md, or the NYC/LON numbers.
