# Findings

**Summary:** The cause is timezones, not rounding. `day_window` reads the store's UTC offset and then never uses it, so every store's day is counted from UTC midnight to UTC midnight. That is wrong for SYD (+11h) and NYC (−5h) and only right for LON (offset 0). The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` reads the offset, but
   `lib/window.sh:6` `  start=$2` and `lib/window.sh:7` `  end=$(( $2 + 86400 ))` leave it out.
2. `README.md:4` `A store's day runs from its local midnight to the next one; \`data/stores.tsv\` has each` is the intended behaviour. Local midnight in UTC epoch = `utc_midnight - offset`.
3. `data/stores.tsv:1` `SYD	39600`, `data/stores.tsv:3` `NYC	-18000`. Offsets are in seconds east of UTC.
4. The log shows the same window for every store, even with different offsets:
   `logs/report.log`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600` and `... window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`.
5. I checked this against the repo data with awk. `sh bin/report.sh SYD 1796256000` gives `SYD 2106.81` (the UTC window). The local window [1796216400, 1796302800) gives 2192.90 (48 rows in both).
   The log's `SYD rows=48 total=141236.17` comes from a different or larger data set than `data/sales.tsv`, so the absolute numbers don't match. The window bug is the same.
6. `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` The log's "float drift 0.0004" warnings are below a cent. This is a red herring for the reported gap. Summing in integer cents would be harmless hardening but is not the fix.

## Hypotheses
- Fix: in `day_window`, `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`. Verify that SYD 1796256000 then gives 2192.90, NYC uses the window [1796274000, 1796360400), and LON is unchanged.
- Note: `sh` arithmetic with a negative offset (`- -18000`) works in `$(( ))` because the value is substituted as a number. Still, test NYC.

## Open questions
- No DST handling: the offsets are fixed (SYD +11 is the DST value in December). This is fine for the data as given.
- I don't know which data set produced the log's 141236.17.

## Where to look first
- `lib/window.sh`: the only change needed.
- `bin/report.sh:9-12`: the caller; it needs no change.

## Not examined
- I did not read `logs/report.log` in full; most of it is etl/DEBUG noise. I grepped for the `window` and `report` lines.
