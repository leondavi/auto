# Findings

**Summary:** The cause is the timezone, not rounding. `day_window` reads the store's UTC offset and then never uses it, so every store's "day" runs from UTC midnight to UTC midnight. For SYD (+11h) and NYC (-5h) that is the wrong 24 hours. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` reads the offset: `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. But `lib/window.sh:6` `start=$2` and `lib/window.sh:7` `end=$(( $2 + 86400 ))` ignore it.
2. `data/stores.tsv:1` `SYD	39600`, `data/stores.tsv:3` `NYC	-18000`, `data/stores.tsv:2` `LON	0`. LON is the only store that comes out right.
3. The log shows UTC windows even though it knows the offset. `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600` (1796256000 = 2026-12-03 00:00 UTC). `logs/report.log:1654` shows the same start/end for NYC with `tz_offset=-18000`.
4. Rounding is a red herring. `lib/sum.sh:4` `awk '{ s += $1 } END { printf "%.2f\n", s }'` rounds once at the end; the log warns about drift in the ~1e-4 range (`logs/report.log:13` `WARN  sum     float drift 0.000477 in partial (rounded at end)`). That cannot explain a large shortfall.
5. Reproduced. `sh bin/report.sh SYD 1796256000` gives `SYD 2106.81` with window 1796256000–1796342400. Summing SYD over the local-day window [1796256000-39600, +86400) = [1796216400, 1796302800) with awk gives 2192.90 (48 rows either way). The log's total (`logs/report.log:1214` `SYD rows=48 total=141236.17`) is on a different scale from data/sales.tsv; the log probably came from production data.

## Hypotheses / fix
Local midnight in UTC = UTC midnight − offset. In `day_window` use `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. Test: `sh bin/report.sh SYD 1796256000` should print 2192.90, and NYC's window should start at 1796274000. If you also want to tidy sum.sh, summing integer cents is optional; it is not the bug.

## Open questions
- Whether `bin/report.sh:2`'s contract ("the day given as its UTC midnight") should stay. The fix above keeps it.
- No DST handling: the offsets are fixed in stores.tsv. Not needed for 2026-12-03.

## Where to look first
`lib/window.sh` (the bug), then `bin/report.sh:9-12` (the caller).

## Not examined
I did not read most of logs/report.log (2403 lines, mostly etl/sum noise) or README.md.
