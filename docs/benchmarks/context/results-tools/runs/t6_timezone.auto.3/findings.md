# Findings: wrong daily totals (t6_timezone)

**Summary:** The cause is the time window, not rounding. `day_window` looks up each store's UTC offset and then never uses it, so every store's "day" is the UTC day. Only LON (offset 0) comes out right. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` reads the offset: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. Lines 6–7 then ignore it: `  start=$2` and `  end=$(( $2 + 86400 ))`.
2. `data/stores.tsv:1-3`: `SYD	39600`, `LON	0`, `NYC	-18000` (seconds east of UTC).
3. `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. Start is the UTC midnight of 2026-12-03, unshifted, even though the log shows the offset. Line 1654 shows the same for NYC (`tz_offset=-18000`, same start/end).
4. `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`. The production data is not in this repo: the local `data/sales.tsv` gives much smaller amounts.
5. Local reproduction for day 1796256000 (2026-12-03):
   - `sh bin/report.sh SYD 1796256000` → `SYD 2106.81` (UTC window).
   - Correct local-day window [1796216400, 1796302800) → 48 rows, **2192.90**.
   - `sh bin/report.sh NYC 1796256000` → `NYC 2725.90`. Correct window [1796274000, 1796360400) → 38 rows, **2225.52**.
6. `lib/sum.sh:2` says `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` The log has many `WARN sum float drift 0.000xxx` lines. The drift is under 0.001, so it cannot explain gaps of tens or thousands. This is a red herring.

## Hypotheses (confirmed locally)
- A store's local day starts at UTC midnight minus its offset. The fix is `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))` in `lib/window.sh:6-7`. To check: rerun the two commands in observation 5 and expect SYD 2192.90 and NYC 2225.52. LON should not change.

## Open questions
- DST: the offsets are fixed numbers. Sydney is at +11 (39600) in December, which is correct for this date, but a fixed table will be wrong for other seasons. The fix may need IANA zones or per-date offsets. Ask whether that is in scope.
- I could not compare against the production total 141236.17, because the production sales data isn't here.

## Where to look first
- `lib/window.sh`: the bug.
- `bin/report.sh:12`: the filter `$1 >= a && $1 < b` is fine.

## Not examined
- I paged through only part of `logs/report.log` (2404 lines, mostly ETL/sum noise). I searched it for SYD, window, ERROR and total.
- `README.md`: not read.
