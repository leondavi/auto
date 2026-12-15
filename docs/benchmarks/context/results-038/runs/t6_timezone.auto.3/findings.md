# Findings

**Summary:** The cause is the timezone, not rounding. `day_window` reads the store's UTC offset and then never uses it, so every store's "day" runs from UTC midnight to UTC midnight. For SYD (+11h) that is the wrong 24 hours. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`: the offset is looked up, but:
   `lib/window.sh:6` `  start=$2` and `lib/window.sh:7` `  end=$(( $2 + 86400 ))`: the offset is never applied.
2. `data/stores.tsv:1` `SYD	39600` (+11h), `data/stores.tsv:3` `NYC	-18000`, `data/stores.tsv:2` `LON	0`. Only LON comes out right.
3. `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`: the window is exactly the UTC day (1796256000 = 2026-12-03T00:00Z), even though the offset is known. NYC at line 1654 shows the same pattern.
4. I re-ran the SYD 2026-12-03 total on the repo's `data/sales.tsv` with awk:
   - local-day window `[day-39600, day+86400-39600)`: 48 rows, **2192.90**
   - current UTC window: 48 rows, **2106.81**
   The UTC total is too low, which matches the complaint. The log's `SYD rows=48 total=141236.17` (line 1214) does not match the repo data, so the log probably came from production data.
5. `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`: this is a red herring. Float summing of about 48 two-decimal values is off by far less than a cent. It does not explain the gap.

## Hypotheses
- Fix: in `day_window`, use `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. A local midnight equals UTC midnight minus the offset. Test it with `sh bin/report.sh SYD 1796256000` and expect `SYD 2192.90`. Check NYC as well: its window should start at 1796256000+18000.

## Open questions
- Do any stores observe DST? A fixed offset per store would be wrong across transitions. stores.tsv only holds static offsets.
- I did not check whether the log total (141236.17) comes from a different dataset.

## Where to look first
- `lib/window.sh`: the whole bug is here.
- `bin/report.sh:9-12`: the caller. It needs no change.

## Not examined
- I did not read the rest of logs/report.log (139 KB) beyond the window lines.
- I did not audit the rounding in sum.sh beyond the reasoning above.
