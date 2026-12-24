# Findings

**Summary:** The cause is a timezone bug, not rounding. `day_window` reads the store's UTC offset and then never uses it, so every store's "day" is counted as the UTC day instead of the store's local day. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`: the offset is computed, but lines 6–7 ignore it:
   `lib/window.sh:6` `  start=$2` and `lib/window.sh:7` `  end=$(( $2 + 86400 ))`
2. `data/stores.tsv:1` `SYD	39600` (+11h), `data/stores.tsv:3` `NYC	-18000` (−5h), `LON	0`. LON comes out right by chance, and every store with a non-zero offset is wrong.
3. I ran `sh bin/report.sh SYD 1796256000` (2026-12-03 00:00 UTC). It printed `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`.
4. I summed SYD sales by hand over the local-day window [1796256000−39600, +86400) = [1796216400, 1796302800) and got **2192.90**.
5. Rounding is a red herring. The log's WARN lines show sub-cent drift, for example `logs/report.log:13` `1796256323 WARN  sum     float drift 0.000477 in partial (rounded at end)`. `lib/sum.sh:2` has a TODO about rounding, but that drift is far too small to explain an ~86 gap.

## Hypotheses / fix
In `day_window`, use `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. Local midnight = UTC midnight − offset. To test it: SYD 1796256000 should give 2192.90. Also check NYC (its window should start 18000s *after* UTC midnight) and confirm LON does not change.

## Open questions
- I did not get the till's real figure. 2192.90 is my computed expectation, not the till's number.
- Store offsets are fixed numbers in the file, with no DST. Sydney is on +11 in December, so that is fine for this date, but other dates may need DST handling. The file has no way to express it.
- Unknown stores fall back to offset 0 (`lib/window.sh:5`). That may hide data errors.

## Where to look first
`lib/window.sh` is the only change needed. `bin/report.sh` calls it at line 9.

## Not examined
I did not read the full report.log, beyond confirming that its WARN lines are sub-cent drift. I did not check NYC or LON totals numerically. `sum.sh` could use integer cents for robustness, but that is optional.
