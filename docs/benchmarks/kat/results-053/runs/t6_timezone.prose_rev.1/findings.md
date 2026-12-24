# Findings

- **Summary:** The cause is a timezone bug, not rounding. `day_window` reads the store's UTC offset and then never applies it, so every store is summed over the UTC day. Only LON (offset 0) comes out right. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` — `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is read correctly (SYD is 39600).
2. `lib/window.sh:6-7` — `  start=$2` and `  end=$(( $2 + 86400 ))`. `offset` is never used, so the window is the UTC day. The README says a store's day runs from its local midnight to the next one.
3. `bin/report.sh:9-12` — `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")` and the awk filter `$2 == s && $1 >= a && $1 < b`. This consumes the window as `[start, end)` in epoch seconds, and the caller needs no change.
4. `data/stores.tsv:1-3` — `SYD	39600`, `LON	0`, `NYC	-18000`. The offsets are seconds east of UTC. A local midnight in UTC terms is therefore `utc_midnight - offset`.
5. I ran `sh bin/report.sh SYD 1796256000` (2026-12-03 UTC midnight) and got `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`.
6. Using the shifted window `[1796216400, 1796302800)` (start = day - 39600), an awk sum over `data/sales.tsv` gives 2192.90 over 48 rows. The UTC window also matches 48 rows, so the row count is the same and the set of rows differs. The gap is 86.09.
7. `logs/report.log:1212` — `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The log shows the same unshifted window even though it records `tz_offset=39600`.
8. `lib/sum.sh:2-4` — the TODO says `check rounding; awk adds floats and %.2f rounds once at the end.` The log has many WARN lines such as `logs/report.log:13` — `1796256323 WARN  sum     float drift 0.000477 in partial (rounded at end)`. Every drift I saw is below 0.001, far too small to explain a gap of this size. This is a red herring.

## Hypotheses
- **Proven for the mechanism:** the offset is ignored. In `day_window`, set `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. Test with `sh bin/report.sh SYD 1796256000`. The window should print as start=1796216400 end=1796302800. NYC (-18000) should shift the other way, to start=1796274000, and LON should not change.
- **Possible follow-up, not proven:** a DST-observing store would need a real timezone database, but `stores.tsv` has fixed offsets, so that does not apply here.

## Open questions
- The 2106.81 I got locally and the log's `SYD rows=48 total=141236.17` (`logs/report.log:1214`) differ by a lot. I did not find out why. The log may come from a different or larger data set than `data/sales.tsv`, or the amounts may be in different units. I also did not confirm what the till shows. After the fix, compare against the till figure if one is available.
- Whether the "far below" gap is explained by the shift alone. In the local data the shifted total (2192.90) is only about 4% higher than the unshifted one, so check this with the real data.
- The log shows `tz_offset=39600` in the `report` message, but `bin/report.sh` does not print that. The log may come from a different version of the script.

## Where to look first
- `lib/window.sh:6-7`, which is where the fix goes.
- Then `bin/report.sh:11`, where you can add `tz_offset` to the debug echo if you want it to match the log format.
- `lib/sum.sh` should be left alone, apart from optionally clearing the TODO.

## Not examined
- Most of `logs/report.log` (139 KB). I only searched for SYD, WARN and ERROR, and did not check the other stores' windows in it.
- The contents of `data/sales.tsv` beyond the two awk sums above.
- The NYC and LON totals. I expect LON to be unaffected and NYC to be wrong in the same way.
- The git history, which is a single commit.
