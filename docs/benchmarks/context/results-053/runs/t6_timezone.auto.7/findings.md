# Findings

**Summary:** Not rounding. `day_window` reads each store's UTC offset but never applies it, so every store's day is the UTC day. Sydney (+11h) loses 11 hours of its local day and gains 11 hours of the next day. The fix belongs in `lib/window.sh`.

## Observations
- `lib/window.sh:4` reads the offset: `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The variable is never used again.
- `lib/window.sh:6-7`: `start=$2` / `end=$(( $2 + 86400 ))`. This is the UTC window, not the store's local window.
- `data/stores.tsv:1` `SYD	39600`, `:3` `NYC	-18000`, `:2` `LON	0`. Only LON comes out right by chance.
- `logs/report.log:1212`: `window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. 1796256000 is 2026-12-03 00:00 UTC, so the offset was logged but not applied.
- `logs/report.log:1214`: `SYD rows=48 total=141236.17`
- `lib/sum.sh:2` has a rounding TODO: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring. Float drift is far below a cent at these sizes, so it cannot explain a total that is "far below".

## Hypotheses (likely; not run)
- Fix: `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`. Local midnight in UTC = UTC midnight − offset. For SYD that gives start=1796216400.
- How to test: `sh bin/report.sh SYD 1796256000` before and after the fix. Compare with an awk sum of `data/sales.tsv` over [1796216400, 1796302800). Also check that NYC moves +5h and LON is unchanged.

## Open questions
- Is the offset fixed, or should it follow DST? Stores.tsv has one static offset per store (SYD +11 is the December DST value). If other dates matter, a static offset is wrong part of the year.
- I did not see the script that wrote report.log; its log line includes tz_offset, which bin/report.sh does not print.

## Where to look first
- `lib/window.sh`: the one-line fix.
- `bin/report.sh:9-12`: uses the window as [start, end).

## Not examined
- I read only the SYD lines of logs/report.log, not the whole file.
- I did not inspect `data/sales.tsv` or run any script.
