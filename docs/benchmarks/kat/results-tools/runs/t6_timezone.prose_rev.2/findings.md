# Findings

**Summary:** The cause is a timezone bug, not rounding. `day_window` reads each store's UTC offset and then ignores it, so every store's "day" is the UTC day. Fix belongs in `lib/window.sh`. Sydney (+11h) is the most visibly wrong store, and NYC (-5h) is wrong the other way.

## Observations
1. `lib/window.sh:4-5` reads the offset, and the default makes a missing store silently UTC:
   - `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `  : "${offset:=0}"`
2. `lib/window.sh:6-7` never uses `offset`. The window is the plain UTC day:
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
3. `bin/report.sh:2` and `README.md:4` say the day is the store's local day, and `$2` is the day's UTC midnight:
   - `# Total sales for one store and one day (the day given as its UTC midnight).`
   - `A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds.`
4. `data/stores.tsv:1-3` has the offsets (tab-separated):
   - `SYD	39600`
   - `LON	0`
   - `NYC	-18000`
5. `logs/report.log:1212` shows the window used for Sydney. The start is the UTC midnight, with no offset applied:
   - `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   - `logs/report.log:1654` shows the same for NYC: `start=1796256000 end=1796342400 tz_offset=-18000`.
   - The log knows `tz_offset` but the window is still `[1796256000, 1796342400)`.
6. Reproduced with `sh bin/report.sh SYD 1796256000`. It printed `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`.
7. With the offset applied, the local-day window is `[1796256000-39600, +86400)`, which is `[1796216400, 1796302800)`. An awk check over `data/sales.tsv` gives 48 rows and 2192.90 for SYD. The rows=48 matches `logs/report.log:1214` (`1796258697 INFO  report  SYD rows=48 total=141236.17`).
   - The sign convention is "local = UTC + offset", so local midnight in UTC is `utc_midnight - offset`.
   - SYD local midnight is 11h before UTC midnight, so the correct window starts earlier.
8. Rounding is a red herring.
   - `lib/sum.sh:2` has the TODO: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   - `lib/sum.sh:4` is `  awk '{ s += $1 } END { printf "%.2f\n", s }'`.
   - The log has many `WARN  sum     float drift 0.000477 in partial (rounded at end)` lines. All the drifts I saw are below 0.001, so they can't explain a large shortfall.
   - Most of the log (2404 lines) is `etl row=... ok`, `DEBUG sum partial=...` and `rendering page` noise, all of it unrelated to the window.

## Hypotheses
- **Root cause (high confidence):** `day_window` doesn't apply `offset`. Proposed fix: `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`.
  - Test: `sh bin/report.sh SYD 1796256000` should then print `window ... start=1796216400 end=1796302800` and a total near 2192.90.
  - LON (offset 0) should be unchanged.
  - NYC's window should become `[1796274000, 1796360400)`.
- **Possible secondary issue:** `: "${offset:=0}"` makes an unknown store silently UTC. Consider failing loudly instead. This is optional.
- **Possible secondary issue:** awk float summation has tiny drift. A final `%.2f` is fine in practice here, so I would leave `lib/sum.sh` alone unless finance asks.

## Open questions
- The log's SYD total is `141236.17`, but the local repro with the current `data/sales.tsv` gives `2106.81` (UTC window) and `2192.90` (local window). The sales file here is probably a smaller sample than last night's production data, so I couldn't reproduce the absolute numbers. The row count (48) does match.
- I don't know whether `2026-12-03` in the report is the UTC-midnight epoch `1796256000`. The log shows this start for both SYD and NYC, so that is likely the argument used.
- Do callers pass the UTC midnight of the store's local date? The usage text implies so. A SYD local date of 12-03 is then the window starting at 12-02 13:00 UTC.
- I did not check `data/sales.tsv` for rows that sit exactly on a boundary, or for malformed or non-numeric amounts.

## Where to look first
1. `lib/window.sh:6-7`: the fix goes here.
2. `bin/report.sh:9-12`: consumes `start`/`end` and the awk filter `$1 >= a && $1 < b`. This is fine as is.
3. `data/stores.tsv`: offsets, for verifying the signs.
4. `lib/sum.sh`: only if rounding is revisited.

## Not examined
- Logs after line 742, other than a grep for WARN/window/report lines. The log is mostly repetitive noise.
- DST handling. Offsets are fixed seconds, and the README defines them that way.
- Git history (a single commit).
- `data/sales.tsv` content beyond the one SYD aggregate.
