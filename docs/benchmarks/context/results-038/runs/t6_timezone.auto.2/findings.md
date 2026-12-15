# Findings

**Summary:** The cause is the timezone, not rounding. `day_window` reads the store's UTC offset but never uses it, so every store is summed over the UTC day instead of its local day. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`: the offset is computed here, but lines 6–7 ignore it:
   `lib/window.sh:6` `  start=$2` and `lib/window.sh:7` `  end=$(( $2 + 86400 ))`
2. `data/stores.tsv:1` `SYD	39600` (UTC+11), `data/stores.tsv:3` `NYC	-18000`, `data/stores.tsv:2` `LON	0`. Only LON comes out right today.
3. `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`: the window is exactly the UTC day (1796256000 = 2026-12-03 00:00 UTC), even though tz_offset is known. NYC has the same problem at `logs/report.log:1654`.
4. `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is the rounding lead finance suspected. A float error would be under a cent, so it can't explain a total that is "far below" the till.
5. Check run against the repo data (awk): SYD over the UTC day = 2106.81, SYD over the local day [day-39600, day+86400-39600) = 2192.90. The log's total (`logs/report.log:1214` `SYD rows=48 total=141236.17`) comes from a different dataset than `data/sales.tsv`.

## Fix
Local midnight is the UTC midnight minus the offset: `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))` in `lib/window.sh`. DST is not modelled, since stores.tsv holds a fixed offset.

## Open questions
- Should the offset follow DST? stores.tsv has one static offset, so DST days would be 23 or 25 hours long.
- Whether to also make sum.sh sum in integer cents. It is harmless, but it is not the cause.

## Where to look first
`lib/window.sh` (the bug), then `bin/report.sh:9-12` (its caller).

## Not examined
I did not read all of logs/report.log; I only searched it for the window lines and the SYD total. I didn't read README.md.
