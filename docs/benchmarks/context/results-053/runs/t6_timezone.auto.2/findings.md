# Findings

**Summary:** The cause is the store's day window, not rounding. `day_window` looks up the store's UTC offset but never uses it, so every store is summed over the UTC day instead of its local day. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` reads the offset: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. But lines 6–7 ignore it:
   `  start=$2`
   `  end=$(( $2 + 86400 ))`
2. `data/stores.tsv` gives offsets in seconds: `SYD	39600`, `LON	0`, `NYC	-18000`.
3. In `logs/report.log:1212`, SYD and NYC get the same UTC window: `window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. NYC at line 1654 has the same start and end. 1796256000 is 2026-12-03 00:00 UTC.
4. `logs/report.log:1214`: `SYD rows=48 total=141236.17`.
5. `lib/sum.sh:2` has a rounding TODO: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` Adding floats and rounding once with %.2f cannot make a total "far below" the till. This is a red herring.

## Hypothesis / fix
The local day starts at local midnight, which in UTC is `utc_midnight - offset`. In window.sh, use `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. For SYD, the start becomes 1796256000 - 39600 = 1796216400. To test: run `sh bin/report.sh SYD 1796256000` before and after the change and compare the totals and the window line on stderr. LON's output should stay the same. Also check the sign convention with NYC: its start should be 1796274000.

## Open questions
- I have not checked whether the till's figures match the corrected total, because I had no till data.
- DST is not handled: the offsets are fixed. Sydney is on DST (+11) in December, which matches 39600.

## Where to look first
`lib/window.sh` is the fix. `bin/report.sh:9-12` is the caller and needs no change.

## Not examined
I did not read most of logs/report.log (it is 139 KB). I only looked at the SYD/NYC window lines. I did not run the script.
