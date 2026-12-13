# Findings: wrong daily totals (SYD 2026-12-03)

**Summary:** Not a rounding problem. The cause is that `day_window` in `lib/window.sh` reads each store's UTC offset and then ignores it. So every store's "day" is the UTC day, not the store's local day. This is wrong for SYD (+39600) and NYC (-18000), and correct only by chance for LON (offset 0). The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` reads the offset: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. It is never used afterwards:
   - `lib/window.sh:6`: `  start=$2`
   - `lib/window.sh:7`: `  end=$(( $2 + 86400 ))`
2. `README.md:4` gives the intended behaviour: "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds."
3. `data/stores.tsv:1` `SYD	39600`, `:2` `LON	0`, `:3` `NYC	-18000`.
4. The log shows the UTC window being used even though the offset is known. `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. NYC has the same problem at `logs/report.log:1654`: `... window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`.
5. I checked this against the data in the repo, for day 1796256000 (2026-12-03 00:00 UTC):
   - `sh bin/report.sh SYD 1796256000` gives `SYD 2106.81`, using the window 1796256000–1796342400.
   - Over the correct local window, [1796256000-39600, +86400) = [1796216400, 1796302800), awk finds **48 rows, 2192.90**. That row count matches the log's `SYD rows=48` (`logs/report.log:1214`).
   - NYC: the report gives `2725.90`. The local window [1796274000, 1796360400) gives 38 rows, 2225.52.
6. The rounding lead is a red herring. `lib/sum.sh:2` has `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`, and the log's `WARN sum float drift 0.000xxx` lines are all below 0.001. That is far too small to explain a large shortfall.

## Hypotheses (well supported)
- Correct window: `start = day - offset` and `end = start + 86400`. Local midnight in UTC is the UTC midnight minus the offset (east is positive). Test: SYD should cover [1796216400, 1796302800) and give 2192.90 with the repo data; LON should stay unchanged.

## Open questions
- The log total `141236.17` (`logs/report.log:1214`) doesn't match the repo data (2192.90). The log was probably produced from production data. The row count does match.
- DST is not handled: the offsets in `stores.tsv` are fixed. Sydney uses DST in December (+11 = 39600, which is consistent). Days that cross a DST change would still be wrong, but that is outside this bug.
- Whether to keep the window boundary inclusive at the start and exclusive at the end (`bin/report.sh:12` uses `$1 >= a && $1 < b`). That looks correct.

## Where to look first
- `lib/window.sh`: the one place to fix (use `$offset` in `start`).
- `bin/report.sh:9-12`: consumes the window. It needs no change.

## Not examined
- I only searched `logs/report.log` (2404 lines) for SYD, window and ERROR, and skimmed the first 742 lines. The rest is ETL/sum noise.
- I didn't change `lib/sum.sh`. Float summing is fine at this scale.
