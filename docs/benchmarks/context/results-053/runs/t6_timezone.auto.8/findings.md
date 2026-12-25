# Findings

**Summary:** The cause is a time-zone bug, not rounding. `day_window` looks up each store's UTC offset but never uses it, so every store's day runs from UTC midnight to UTC midnight. SYD (+11h) and NYC (-5h) get the wrong 24h of sales. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`: the offset is read, but
   `lib/window.sh:6` `  start=$2` and `lib/window.sh:7` `  end=$(( $2 + 86400 ))` ignore it.
2. `data/stores.tsv:1` `SYD	39600` (and `NYC	-18000`, `LON	0`). LON is the only store that comes out right.
3. `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. 1796256000 is 2026-12-03 00:00 UTC, so the window is UTC-based even though the offset is known.
4. `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` Adding floats like this can be off by a cent at most. It cannot make the total "far below" the till.

## Hypothesis (where the fix goes)
The local day starts at UTC midnight minus the offset: `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`. For SYD on 2026-12-03 that means start=1796216400. To test, run `sh bin/report.sh SYD 1796256000` before and after the change and compare against the SYD rows in data/sales.tsv. LON should not change.

## Open questions
- I did not check whether the log's "window" lines come from a newer version of report.sh: the log prints `tz_offset=`, the current script does not.
- I don't know if any store has DST. stores.tsv only holds fixed offsets.

## Where to look first
lib/window.sh, the only place the window is computed.

## Not examined
I did not read the rest of report.log or data/sales.tsv, and I did not run the script.
