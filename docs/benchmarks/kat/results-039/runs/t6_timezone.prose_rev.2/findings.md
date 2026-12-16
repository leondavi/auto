# Findings

**Summary:** The cause is a timezone bug, not rounding. `day_window` in `lib/window.sh` reads the store's UTC offset and then never uses it, so every store's "day" is the UTC day. Sydney (+11h) is the most affected because its local day starts 11h before UTC midnight.

## Observations
1. `lib/window.sh:4` — `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is read correctly.
2. `lib/window.sh:6-7` — `  start=$2` and `  end=$(( $2 + 86400 ))`. `offset` is never applied. The window is the UTC day. The README (`README.md:4`) says a day runs from local midnight to the next one.
3. `data/stores.tsv:1-3` — `SYD	39600`, `LON	0`, `NYC	-18000`. LON has offset 0, so it is correct by accident. NYC is also wrong but less visibly, and SYD is the worst.
4. `bin/report.sh:12` — the filter is `$2 == s && $1 >= a && $1 < b`. It is fine as long as the window is right.
5. Reproduced. 2026-12-03 UTC midnight is 1796256000.
   - `sh bin/report.sh SYD 1796256000` gives `SYD 2106.81`.
   - With the window shifted by the offset, start = 1796256000-39600 = 1796216400 and end = 1796302800. An awk sum over `data/sales.tsv` for SYD gives 2192.90 over 48 rows.
   - So the report is short by about 86.09 in this data. The `data/` sample may not match production volumes, since the user reports "far below".
6. `lib/sum.sh:2` — `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and `lib/sum.sh:4` — `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. This is the red herring. Float drift is ~0.0005 at most (the log at `logs/report.log:13` says `WARN  sum     float drift 0.000477 in partial (rounded at end)`). It cannot explain a gap of dollars.

## Hypotheses
- Fix: in `day_window`, use `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. Test: `sh bin/report.sh SYD 1796256000` should print the total for the window 1796216400..1796302800. My awk check gives 2192.90, and LON should stay unchanged.
- The offset is a fixed per-store number, so DST is not modelled. Sydney is on DST in December (+11h) and the file has 39600, which is consistent. It would be wrong in winter. That is out of scope unless the next agent wants to handle it.
- `: "${offset:=0}"` on `lib/window.sh:5` silently treats an unknown store as UTC. Consider whether that should be an error.

## Open questions
- I did not confirm Sydney's till figure. The sample data differs by only about 86 from the correct total, and the real data may be larger.
- I did not check whether `logs/report.log` contains any store-specific window lines. Its Sydney lines may use a different store label, because grep for "Sydney" found nothing. The code uses `SYD`.

## Where to look first
- `lib/window.sh` — the fix belongs here (lines 6-7).
- `bin/report.sh:9-12` — a caller that only passes the window through. It should need no change.

## Not examined
- `logs/report.log` (139 KB) beyond the first 25 lines. It is mostly etl/debug noise, and the cause is already established from the code and a reproduction.
- `lib/sum.sh` rounding changes. I judged them unnecessary.
- Git history. There is only one commit.
