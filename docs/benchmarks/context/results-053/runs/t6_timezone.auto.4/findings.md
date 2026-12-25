# Findings

**Summary:** Not a rounding problem. `day_window` looks up each store's UTC offset but never uses it, so every store's day is summed as a UTC day. SYD (+11h) loses about 11 hours of its local day, and NYC (-5h) is shifted the other way. The fix belongs in `lib/window.sh`.

## Observations
- `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`: the offset is read here.
- `lib/window.sh:6` `  start=$2` and `lib/window.sh:7` `  end=$(( $2 + 86400 ))`: the offset is never applied.
- `data/stores.tsv:1` `SYD	39600`, `data/stores.tsv:3` `NYC	-18000`, `data/stores.tsv:2` `LON	0`. Only LON is correct today.
- `bin/report.sh:2` `# Total sales for one store and one day (the day given as its UTC midnight).`: the window is passed to the awk filter at `bin/report.sh:12`.
- `logs/report.log:13` `1796256323 WARN  sum     float drift 0.000477 in partial (rounded at end)`: many lines like this exist. The drift is tiny (under 0.001) and gets rounded at the end. It is a red herring for the large SYD shortfall.

## Hypotheses (very likely)
The local day [00:00, 24:00) for the date whose UTC midnight is D is the UTC range [D - offset, D - offset + 86400). The fix is `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. To test: run `sh bin/report.sh SYD <epoch of 2026-12-03T00:00Z>` before and after the change. The SYD total should rise, and LON should not change.

## Open questions
- DST: the offsets are fixed (SYD +11 is summer time in December). This is fine for this date. It would be wrong across DST changes, but the data model only has fixed offsets.
- I did not check the sign convention against a till total, because no till figure is in the repo.

## Where to look first
- `lib/window.sh`: the one-line fix goes here.
- `lib/sum.sh`: only if you want to confirm that the summing and rounding are sound.

## Not examined
- I did not read `lib/sum.sh` or `data/sales.tsv` in detail, and I did not run the report. The cause is plain from the code.
