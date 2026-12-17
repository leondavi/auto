# Findings

- **Summary:** The cause is not rounding. `day_window` reads each store's UTC offset and then ignores it, so every store's "day" is the UTC day. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4-8` computes `offset` but never uses it:
   - `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
   
   The window is always [UTC midnight, +86400). The README (`README.md:4`) says "A store's day runs from its local midnight to the next one", with offsets in seconds in `data/stores.tsv`.
2. `data/stores.tsv:1-3` holds `SYD	39600`, `LON	0` and `NYC	-18000`. LON has offset 0, so it is unaffected, which fits the report of only "some stores" being wrong. SYD (+11h) and NYC (-5h) are both shifted.
3. Repro, run by me:
   - `sh bin/report.sh SYD 1796256000` (2026-12-03 UTC midnight) printed `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`.
   - Shifting the window by the offset gives the right answer: awk over `data/sales.tsv` with start = day - 39600 and end = start + 86400 matched 48 rows summing to 2192.9.
   - So the reported total is about 86 low in this repro. I don't know the till figure, so I haven't confirmed that 2192.90 is the intended total. It is the offset-corrected one.
   - The task says "far below"; I only measured this one gap.
4. `bin/report.sh:12` filters `$1 >= a && $1 < b` on the window, so it is correct once the window is correct. The `-v a="$start" -v b="$end"` values come straight from `day_window`.
5. `lib/sum.sh:2-4` has a finance TODO, "check rounding; awk adds floats and %.2f rounds once at the end". It is a red herring. The log line `WARN  sum     float drift 0.000477 in partial (rounded at end)` (`logs/report.log:13`) shows drift of under a thousandth of a cent, far too small to explain a gap of dozens of currency units.
6. `logs/report.log` has no Sydney entries (grep for "Sydney" found nothing). It is mostly etl/sum/report noise, so I didn't read it in full. Stores appear only as `store=LON/NYC` page-rendering lines.

## Hypotheses
- Proven by the repro: the missing offset in `day_window` is the main cause. Test: change `start` to `$2 - offset` and `end` to `start + 86400`. Then `sh bin/report.sh SYD 1796256000` should give 2192.90, and LON should stay unchanged.
- NYC is also wrong today, with the window shifted the other way (offset -18000). Check it after the fix.

## Open questions
- Is the `day` argument always UTC midnight? `bin/report.sh:2` says so. For SYD, local 2026-12-03 starts at 2026-12-02T13:00Z, so the window starts before the passed epoch. The sign is `start = day - offset`.
- No DST handling. Offsets are fixed numbers. Sydney is on daylight time in December, so +39600 is right for this date, but it would be wrong in winter. Whether that matters is unknown.
- Whether a trailing-zero formatting issue exists (2192.9 vs 2192.90) is a presentation matter only. `sum.sh` already uses `%.2f`.
- Float summation in `lib/sum.sh` is not the cause. Switching to integer cents would be optional hardening at most.

## Where to look first
- `lib/window.sh:6-8`: the fix goes here. Use `offset` in `start` and `end`.
- `bin/report.sh:7-12`: check the callers and the output after the fix.

## Not examined
- Most of `logs/report.log` (139 KB), since it is noise and has no SYD entries.
- The full contents of `data/sales.tsv`: only the first 12 lines, plus the awk window sums above.
- Git history: there is a single commit.
- Whether sales rows near the window edges have duplicates or malformed rows.
