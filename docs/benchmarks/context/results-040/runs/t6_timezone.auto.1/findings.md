# Findings

**Summary:** The cause is a time zone bug, not rounding. `day_window` looks up each store's UTC offset but never uses it, so every store's day runs from UTC midnight to UTC midnight. For SYD (+11h) that window covers 11:00 on the 3rd to 11:00 on the 4th, local time. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` reads the offset: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`, but lines 6-7 ignore it:
   `  start=$2` / `  end=$(( $2 + 86400 ))`
2. `data/stores.tsv:1` `SYD	39600`, `:3` `NYC	-18000`, `:2` `LON	0`. LON comes out right only because its offset is 0.
3. `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. 1796256000 is 2026-12-03 00:00 UTC, which is the plain UTC day and has no offset applied. Note: the log has a `tz_offset=` field, but the current `bin/report.sh:11` doesn't print one (`echo "window store=$store start=$start end=$end" >&2`). So the log may come from a slightly different version of the script.
4. `lib/sum.sh:2` has a TODO about float rounding (`awk adds floats and %.2f rounds once at the end`). This is a distraction: float error is far below a cent at these sizes and can't explain a total that is "far below" the till.

## Hypotheses
- The fix: a store's local day starts at local midnight, which is `utc_midnight - offset`. So set `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. For SYD on 2026-12-03 that gives 1796216400 to 1796302800. Test it with `sh bin/report.sh SYD 1796256000` before and after the change. The total should rise to match the till.
- Optionally add `tz_offset=$offset` to the stderr line in `bin/report.sh:11` so the output matches the log format.

## Open questions
- The till's actual figure for SYD isn't in the repo, so I couldn't compare against it.
- Whether any store observes DST. `stores.tsv` holds one fixed offset per store (SYD +11 is AEDT, which applies in December).

## Where to look first
- `lib/window.sh`: the whole fix.
- `bin/report.sh`: the caller, to run it and check the result.

## Not examined
- I didn't scan the rest of `logs/report.log` (139 KB) beyond the SYD window line.
- I didn't look at the contents of `data/sales.tsv` or run the report.
