# Findings

**Summary:** The cause is a timezone bug, not rounding. `day_window` reads each store's UTC offset and then ignores it, so every store's "day" is the UTC day. SYD (+11h) and NYC (-5h) get the wrong 24h window. LON (offset 0) is unaffected.

## Observations
1. `lib/window.sh:4-8` reads the offset but never applies it:
   - `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
   The window is exactly UTC midnight to UTC midnight+24h, whatever `offset` is.
2. `README.md:4`: "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." The code contradicts this.
3. `data/stores.tsv`: `SYD	39600`, `LON	0`, `NYC	-18000`. Offsets are seconds east of UTC.
4. `bin/report.sh:9-12` calls `day_window` and filters `$1 >= a && $1 < b` on the sale epoch. The filter is fine. It only inherits the bad window.
5. I ran `sh bin/report.sh SYD 1796256000` (2026-12-03 UTC midnight). It printed `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`. The window start equals the input day, so there is no shift.
6. `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The log shows tz_offset=39600 but start/end are unshifted. NYC has the same problem at line 1654.
7. `lib/sum.sh:2-4` is the rounding the finance team suspects. It has a TODO and sums floats with awk, rounding once at the end. The log has "float drift 0.000477" warnings, for example at `logs/report.log:13`. That drift is under a cent, so it can't explain a total that is far too low. It is a red herring.
8. `logs/report.log:1214` shows `SYD rows=48 total=141236.17`. This is from a different run and doesn't match the 2106.81 I got locally. I didn't reconcile the two (see open questions).

## Hypotheses
- The fix belongs in `lib/window.sh`. Local midnight in epoch seconds is UTC midnight minus the offset, so SYD should be `start = day - 39600` and `end = start + 86400`.
  - For `SYD 1796256000` that gives `start=1796216400 end=1796302800`.
  - NYC: `start = day + 18000`.
  - LON is unchanged.
- To test, run `sh bin/report.sh SYD 1796256000` after the fix. Then compare the result with a manual awk sum of `data/sales.tsv` over `[1796216400,1796302800)` for SYD.
- If the offsets were meant to be fixed, DST would matter. Sydney is on DST in December and +11 matches that, so the fixed offset is correct for this date. A different date might need a different offset.

## Open questions
- Why `logs/report.log:1214` shows 141236.17 for 48 rows while a local run gives 2106.81. The log may come from different or larger data, so I did not check it.
- Whether stores.tsv offsets need DST handling for other dates. The task only concerns 2026-12-03.
- Whether the report should change its rounding. I think not, but finance may want a separate look at `lib/sum.sh`.

## Where to look first
- `lib/window.sh`: the fix goes here (apply `offset` to `start` and `end`).
- `lib/sum.sh`: optional follow-up only, since the drift is under a cent.
- `bin/report.sh`: no change needed, as it passes the window to the filter correctly.

## Not examined
- Whether a `repro.sh` exists (none is in the repo).
- Most of `logs/report.log` (139 KB): I only looked at the head and the window/SYD/ERROR lines.
- Whether sales rows have timestamps in a non-epoch format, or whether sales.tsv has malformed rows. I read only its first 8 lines.
- Git history (a single commit).
