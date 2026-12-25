# Findings

**Summary:** The cause is a timezone bug, not rounding. `day_window` looks up each store's UTC offset and then ignores it, so every store's "day" is the UTC day. SYD (+11h) and NYC (-5h) get the wrong 24h window. LON (offset 0) is right.

## Observations
1. `lib/window.sh:4` reads the offset: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is never used after that:
   - `lib/window.sh:6` `  start=$2`
   - `lib/window.sh:7` `  end=$(( $2 + 86400 ))`
2. `data/stores.tsv:1` `SYD	39600`, `:3` `NYC	-18000`, `:2` `LON	0`
3. The log confirms that SYD's window is the UTC day even though the offset was known: `logs/report.log:1212` `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. Next is `logs/report.log:1214` `... SYD rows=48 total=141236.17`. NYC at `:1654` has the same start/end.
4. Rounding: `lib/sum.sh:2` has a TODO, `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` Summing in double precision with one `%.2f` at the end is off by a cent at most. It cannot explain a total that is "far below".
5. `bin/report.sh:2`: the day is passed in as its UTC midnight. `bin/report.sh:12` filters with `$1 >= a && $1 < b` on epoch seconds.

## Hypothesis (highly likely; I did not run a recomputation)
The local day starts at `utc_midnight - offset`. For SYD that is 11h before UTC midnight. The fix belongs in `day_window`:
`start=$(( $2 - offset )); end=$(( start + 86400 ))`.
To test, run `sh bin/report.sh SYD 1796256000` before and after the change and compare the totals. You can also use awk to count SYD rows in `data/sales.tsv` within [1796216400, 1796302800).

## Open questions
- DST: the offsets are fixed numbers. If a store changes offset during the year, a fixed offset would be wrong for some dates. The data has no tz names, so the fixed offset is probably what is intended.
- I did not check that 1796256000 is 2026-12-03 00:00 UTC.

## Where to look first
- `lib/window.sh`: this is where the fix goes.
- `lib/sum.sh`: optional. You could sum in integer cents, but this is not the reported bug.

## Not examined
I did not read the rest of `logs/report.log` (139 KB), `data/sales.tsv` or the README.
