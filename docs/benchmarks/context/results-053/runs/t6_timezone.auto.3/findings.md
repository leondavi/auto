# Findings

**Summary:** The cause is in the time window, not rounding. `day_window` reads each store's UTC offset but never uses it, so every store's day runs from UTC midnight to UTC midnight. Sydney (+11h) loses its local morning and gets the next local morning instead. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is computed, but then:
   `lib/window.sh:6` `  start=$2` and `lib/window.sh:7` `  end=$(( $2 + 86400 ))`. The offset is never applied.
2. `data/stores.tsv:1` `SYD	39600`, `data/stores.tsv:3` `NYC	-18000`, `data/stores.tsv:2` `LON	0`. Only LON is right today.
3. `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. 1796256000 is 2026-12-03 00:00 UTC, so the offset is logged but the window is the UTC day. `logs/report.log:1654` shows the same thing for NYC.
4. `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring. Rounding at the end is off by cents at most, nowhere near "far below".

## Fix
The local midnight in UTC is `utc_midnight - offset`. So: `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`. For SYD that gives start=1796216400.

## Hypotheses / how to test
Run `sh bin/report.sh SYD 1796256000` before and after the fix. With the fix, the total should cover sales from 1796216400 to 1796302800 in data/sales.tsv. NYC should shift later by 5h. LON should not change.

## Open questions
- Is there a till figure to compare against? None was found in the repo.
- DST: the offsets are fixed numbers, so the store's offset on that date is assumed.

## Where to look first
lib/window.sh (the fix), bin/report.sh:9-12 (where the window is used).

## Not examined
I did not read all of logs/report.log (139 KB) or data/sales.tsv, and I did not run the report.
