# Findings: wrong daily totals (t6_timezone)

**Summary:** The cause is the timezone, not rounding. `day_window` reads the store's UTC offset and then ignores it, so every store's "day" is the UTC day instead of the store's local day. LON (offset 0) comes out right. SYD and NYC are wrong. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh` computes the offset but never uses it:
   - `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `lib/window.sh:6` `  start=$2`
   - `lib/window.sh:7` `  end=$(( $2 + 86400 ))`
2. The README says a day runs from local midnight to the next local midnight, and that `stores.tsv` gives the offset from UTC in seconds (`SYD 39600`, `LON 0`, `NYC -18000`). Local midnight in UTC is `utc_midnight - offset`.
3. The log shows the bug: the windows are the same for every store even though the offsets differ:
   - `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   - `logs/report.log:1654` `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`
4. I recomputed each store's total with the correct window `[day-offset, day-offset+86400)` for day 1796256000 (2026-12-03). I used awk on the current `data/` files:
   - SYD: correct 2192.90 (48 rows). `sh bin/report.sh SYD 1796256000` gives 2106.81, which is too low (matches the report).
   - NYC: correct 2225.52 (38 rows). The script gives 2725.90.
   - LON: correct 2411.00. The script gives 2411.00 (offset 0, so it is unaffected).
5. Rounding is a red herring. `lib/sum.sh` sums floats and rounds once at the end with `%.2f`, and the "float drift 0.000x" WARN lines in the log are below a cent. That cannot explain a difference of tens or hundreds of dollars. The TODO at `lib/sum.sh:2` is noise.
6. The total in the log (`logs/report.log:1214` `... SYD rows=48 total=141236.17`) does not match the current `data/sales.tsv`. The log run probably used other data, for example through the `SALES` env var in `bin/report.sh`. Don't use the log's numbers as test values.

## Hypotheses
- Fix: in `day_window`, set `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. To test, rerun the three stores and compare with the totals in item 4 (SYD 2192.90, NYC 2225.52, LON 2411.00).

## Open questions
- Is any store on DST? The offsets are fixed numbers in the tsv, so the code can't model DST anyway.
- The log has a `tz_offset=` field in the window line, but `bin/report.sh` doesn't print one. The log came from a slightly different build. It doesn't matter for the fix.

## Where to look first
- `lib/window.sh`: the only change needed.
- `bin/report.sh`: the caller, which passes the day as UTC midnight. Its interface is fine.

## Not examined
- I didn't read the whole log. Most of it is etl/rendering noise.
- I didn't check other days.
