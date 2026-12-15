# Findings

**Summary:** The cause is the store's time zone, not rounding. `day_window` looks up the store's UTC offset and then never uses it, so every store's "day" is the UTC day. For SYD (+11h) that window misses the first 11 hours of the local day and takes in 11 hours of the next day. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` reads the offset: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. But lines 6–7 ignore it: `  start=$2` / `  end=$(( $2 + 86400 ))`.
2. `data/stores.tsv:1` `SYD	39600` (+11h). `data/stores.tsv:3` `NYC	-18000` (−5h). `data/stores.tsv:2` `LON	0` (unaffected, which is why only "some stores" are wrong).
3. The log confirms the window was not shifted even though the offset was known: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. 1796256000 is 2026-12-03 00:00 UTC. The next line is `SYD rows=48 total=141236.17`.
4. `lib/sum.sh:2` has the TODO `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring. Float error at this scale is a fraction of a cent, nowhere near "far below".
5. `bin/report.sh:12` filters `$1 >= a && $1 < b` on epoch seconds in column 1 of sales.tsv. The filter is correct once the window is right.

## Hypothesis / fix
Local midnight for a store = UTC midnight − offset. In `day_window`, use `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. SYD 2026-12-03 then becomes 1796216400..1796302800. Test with `sh bin/report.sh SYD 1796256000` before and after the change. The total should change. Also check NYC (start moves +18000).

## Open questions
- No till figure was given, so the corrected SYD total can't be checked against the till.
- DST: stores.tsv has fixed offsets. 39600 is Sydney's summer offset, so it is fine for December, but it would be wrong in winter. That is out of scope unless the fix should be DST-aware.

## Where to look first
`lib/window.sh` (the bug), then `data/stores.tsv` (sign convention: offset = local − UTC).

## Not examined
- Most of `logs/report.log` (139 KB): only the head and the SYD lines were checked.
- `data/sales.tsv` contents.
- `README.md`.
- I did not run the report.
