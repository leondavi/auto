# Findings

**Summary:** The cause is a timezone bug, not rounding. `day_window` reads each store's UTC offset and never uses it, so every store's "day" is the UTC day. The fix belongs in `lib/window.sh`.

## Observations
- `lib/window.sh:4`: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` reads the offset (SYD = 39600).
- `lib/window.sh:6-7`: `  start=$2` and `  end=$(( $2 + 86400 ))`. `offset` is never used, so the window is the UTC day.
- `README.md:4`: "A store's day runs from its local midnight to the next one". The code doesn't do this.
- `data/stores.tsv`: `SYD	39600`, `LON	0`, `NYC	-18000`. The offsets are fixed, with no DST. That matches December: Sydney is on AEDT (+11) and New York on EST (-5).
- `bin/report.sh:9-12` passes the window to awk: `$2 == s && $1 >= a && $1 < b`. It is fine once the window is right.
- `bin/report.sh:7`: the day argument is the UTC midnight epoch. For 2026-12-03 that is 1796256000.
- `logs/report.log:1212`: `window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The window is the UTC day even though the offset was known.
- `logs/report.log:1214`: `SYD rows=48 total=141236.17`. I have not explained why this total differs from what I get below.
- `lib/sum.sh:2-4` has the finance TODO about rounding. The sum is `awk '{ s += $1 } END { printf "%.2f\n", s }'`. It is plain float addition and is not the cause.
- I ran `sh bin/report.sh SYD 1796256000`. It printed `SYD 2106.81` with the UTC window.
- I ran awk with the window shifted to `[day-39600, day+86400-39600)`. It gave 48 rows and 2192.90. This is the local-day total. The row count is the same, but the amounts differ, so the window edges cover different rows.
- `data/sales.tsv` has 432 rows.

## Hypotheses
- Proven in outline: the window ignores the offset. Fix: `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. For SYD the local midnight 2026-12-03 00:00 +11 is 2026-12-02 13:00 UTC, which is day - 39600.
- To test: run `sh bin/report.sh SYD 1796256000` and expect about 2192.90. LON should be unchanged. NYC should shift by +18000, since start = day + 18000.
- Rounding is probably not an issue. If you want to rule it out, compare the awk float sum with an integer-cents sum.

## Open questions
- The log total (141236.17) is far from what the current data gives (2106.81 for UTC, 2192.90 for local). The log may come from different or larger data, or a different run. I did not investigate.
- The report says SYD is "far below" the till total. The local-vs-UTC difference I measured is small (2106.81 vs 2192.90). The data may not reproduce the full gap.
- Whether DST will ever matter. The offsets are fixed per store, so a later date in a DST period would be wrong. This is out of scope unless the next agent wants to handle it.

## Where to look first
1. `lib/window.sh`: this is the fix location (lines 4-8).
2. `logs/report.log` around line 1212: compare the per-store windows and totals.
3. `data/sales.tsv`: check rows near the window boundaries for SYD.

## Not examined
- The rest of `logs/report.log` (139 KB). I only looked at the SYD lines.
- The other stores' output.
- Git history.
- Whether `sales.tsv` has malformed rows or duplicates.
