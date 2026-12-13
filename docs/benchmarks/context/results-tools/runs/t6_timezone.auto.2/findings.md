# Findings: wrong daily totals (Sydney 2026-12-03)

**Summary:** This is not a rounding problem. `day_window` in `lib/window.sh` reads each store's UTC offset but never uses it, so every store's "day" is the UTC day. For SYD (+11h) the report counts the wrong 24 hours. LON (offset 0) is correct and NYC (-5h) is also wrong. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` reads the offset: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. But `lib/window.sh:6-7` ignore it:
   `  start=$2`
   `  end=$(( $2 + 86400 ))`
2. Offsets in seconds, in `data/stores.tsv:1-3`: `SYD	39600`, `LON	0`, `NYC	-18000`.
3. `bin/report.sh:2` says the day argument is "the day given as its UTC midnight". `bin/report.sh:12` filters `$1 >= a && $1 < b` on the epoch in sales column 1.
4. Log, `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The window is plain UTC 2026-12-03 even though the offset is known. NYC has the same problem at `logs/report.log:1654`: `... window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`.
5. Repro: `sh bin/report.sh SYD 1796256000` prints `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`.
   With the local-day window `[1796256000-39600, 1796342400-39600)` = `[1796216400, 1796302800)`, awk over `data/sales.tsv` gives `48 rows, 2192.90`. The 48 rows match `logs/report.log:1214` (`SYD rows=48 total=141236.17`). That log total comes from production data, and the local `data/sales.tsv` is a different, smaller dataset.
6. Rounding is a red herring. `lib/sum.sh:2` has a TODO about float rounding, and the log has many `WARN sum float drift 0.000xxx`. The drift is under 0.001 and cannot explain a large shortfall. Optional: summing in integer cents would remove the drift, but that is not the bug.

## Fix
In `day_window`, local midnight in UTC is `utc_midnight - offset`:
```
start=$(( $2 - offset ))
end=$(( start + 86400 ))
```
Check: SYD gives start 1796216400, LON is unchanged, NYC gives start 1796274000. SYD's 39600 (+11h) matches Sydney summer time (AEDT) in December. Because each store has one fixed offset, every day is 86400 s long, so days when the clocks change are not handled. That is a limitation of the data model.

## Open questions
- DST: offsets are static per store. Days when the clocks change would need 23/25h windows. Not needed for this report.
- The log's SYD total (141236.17) can't be reproduced from the local data, so I couldn't check it against the till figure.

## Where to look first
- `lib/window.sh`: the one-line fix.
- `bin/report.sh`: no change needed.

## Not examined
- The rest of `logs/report.log` (2404 lines), apart from grepping SYD/window/ERROR. It is mostly etl/sum noise.
- README.md.
