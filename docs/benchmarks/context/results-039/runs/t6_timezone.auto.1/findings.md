# Findings

**Summary:** The cause is a timezone bug, not rounding. `day_window` looks up the store's UTC offset but never uses it, so every store's "day" is the UTC day. Sydney (+11h) is the worst hit. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4`: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is read, but lines 6–7 ignore it:
   `lib/window.sh:6`: `  start=$2`
   `lib/window.sh:7`: `  end=$(( $2 + 86400 ))`
2. `data/stores.tsv:1`: `SYD	39600`. Also `NYC	-18000` (line 3) and `LON	0` (line 2). So LON is correct today, and NYC is wrong too, just shifted the other way.
3. `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The window is exactly UTC midnight of 2026-12-03 plus 24h, with no offset applied. NYC at line 1654 has the same start and end.
4. `lib/sum.sh:2`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is not the cause: it rounds once at the end, so any error is under a cent.
5. I re-summed SYD rows in `data/sales.tsv` with awk. The local-day window [1796216400, 1796302800) gives 48 rows and 2192.90. The current UTC window gives 48 rows and 2106.81. The log reports `total=141236.17` (log line 1214), so the log came from a different or bigger dataset than the repo's `data/sales.tsv`. The direction of the error is still the same.

## Hypotheses (high confidence)
Local midnight in UTC is the UTC midnight minus the offset. The fix is in `day_window`:
`start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`.
To test: run `sh bin/report.sh SYD 1796256000` and expect `window ... start=1796216400`. For NYC, expect start=1796274000. LON should stay the same.

## Open questions
- Is a fixed offset enough, or do DST changes matter? stores.tsv holds a single offset. SYD +11 is AEDT, the right value for December. A day with a DST switch would be 23h or 25h long, which this design can't represent.
- The log total doesn't match the repo data (see observation 5). I didn't find out why.

## Where to look first
- `lib/window.sh`: the fix goes here.
- `bin/report.sh:12`: the filter is half-open (`$1 >= a && $1 < b`), which is correct.

## Not examined
- I didn't read most of `logs/report.log` (139 KB). I only searched it for SYD and window lines.
- No repro.sh exists.
