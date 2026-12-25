# Findings

**Summary:** Not a rounding bug. The store's day window ignores the store's timezone offset, so every non-UTC store (SYD, NYC) gets the UTC day rather than its local day. The fix belongs in `lib/window.sh` (`day_window`).

## Observations
1. `lib/window.sh:4` reads the offset: `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. But it is never used: `lib/window.sh:6` `start=$2` and `lib/window.sh:7` `end=$(( $2 + 86400 ))`.
2. `data/stores.tsv:1` `SYD	39600`, `:3` `NYC	-18000`, `:2` `LON	0`. These are offsets in seconds east of UTC.
3. `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The window is UTC midnight of 2026-12-03 to UTC midnight of the next day. For Sydney (UTC+11) that is 11:00 on 12-03 to 11:00 on 12-04 local time, so the morning of 12-03 is missing.
4. `logs/report.log:1214` `SYD rows=48 total=141236.17`
5. `lib/sum.sh:2` has a TODO about float rounding (`awk adds floats and %.2f rounds once at the end`). This is a red herring for this bug. Summing floats and rounding once gives errors of fractions of a cent, not a large shortfall.

## Hypothesis (near-certain)
Local midnight in UTC is `utc_midnight - offset`. Fix:
```sh
start=$(( $2 - offset ))
end=$(( start + 86400 ))
```
This gives SYD start=1796216400 and NYC start=1796274000. LON is unchanged.
How to test: `sh bin/report.sh SYD 1796256000`, and the same for NYC and LON. Compare against the row counts and totals in logs/report.log, or check the sales.tsv rows inside the new window with awk. Expect SYD's total to go up.

## Open questions
- I did not check whether any store has a DST change near this date. stores.tsv holds fixed offsets only.
- Optional: summing in integer cents in sum.sh would be more robust, but that is not the reported bug.

## Where to look first
`lib/window.sh` (the fix). `bin/report.sh:9-12` uses the window.

## Not examined
The rest of logs/report.log and data/sales.tsv in detail. README.md.
