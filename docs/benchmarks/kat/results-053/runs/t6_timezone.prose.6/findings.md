# Findings: Sydney daily total wrong (2026-12-03)

**Summary:** The day window is never shifted by the store's UTC offset. `day_window` in `lib/window.sh` reads the offset into a variable and then ignores it, so every store (SYD included) is summed over the UTC day, not its local day. This is a timezone bug, not a rounding bug. Rounding drift in the logs is about 0.0004 per partial and cannot explain "far below".

## Observations (most important first)

1. `lib/window.sh:4` reads the offset: `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
2. `lib/window.sh:5` defaults it: `: "${offset:=0}"`
3. `lib/window.sh:6-7` never uses it. The window is the raw UTC midnight plus 86400:
   - `start=$2`
   - `end=$(( $2 + 86400 ))`
   So `offset` is dead code. The fix belongs here.
4. `data/stores.tsv` has `SYD	39600` (+11h, Sydney in December is AEDT). `LON 0`, `NYC -18000`.
5. `logs/report.log:1212` shows the bad window for SYD:
   `window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   start = 1796256000 is 2026-12-03T00:00:00Z (UTC midnight). The log records the offset (39600) but the window does not use it. Note the log line format (`tz_offset=` field, `INFO report`) differs from what `bin/report.sh:11` prints (`window store=... start=... end=...` to stderr with no tz field), so the log came from a different version of the script or a wrapper. Not resolved.
6. `logs/report.log:1214` shows `SYD rows=48 total=141236.17`.
7. Correct local-day window for SYD 2026-12-03 is start = 1796256000 - 39600 = **1796216400**, end = start + 86400 = **1796302800**. Local midnight is UTC midnight minus the offset, because the offset is east of UTC. Sign convention to verify: stores.tsv is "offset from UTC in seconds" (README.md:4-5), and the SYD value is positive, so subtract.
8. `bin/report.sh:9` passes `$day` (UTC midnight) and `$here/data/stores.tsv` to `day_window`, so the fix is contained in `lib/window.sh` if the signature stays the same.
9. `data/sales.tsv` has 144 SYD rows total (grep count). The rows are `<unix-seconds> <store> <amount>` (README.md:5). Column 2 is the store, column 3 the amount.
10. Rounding: `lib/sum.sh:2` has `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and `lib/sum.sh:4` is `awk '{ s += $1 } END { printf "%.2f\n", s }'`. `logs/report.log:13,28,32` show `WARN sum float drift 0.000477 / 0.000344 / 0.000405 in partial (rounded at end)`. These are sub-cent drifts, so rounding is not the cause of the large gap.

## Hypotheses

- **H1 (main, high confidence):** Missing offset in `day_window` causes SYD (and any non-zero-offset store) to sum the wrong 24h. Test: after the fix, run `sh bin/report.sh SYD 1796256000` and check that stderr shows `start=1796216400 end=1796302800`. Also compare the total to a direct awk sum over `data/sales.tsv` for `$2=="SYD"` and `$1 >= 1796216400 && $1 < 1796302800`. Expect a total close to the till figure, not 141236.17 (which is the UTC-day figure).
- **H2 (less likely):** The sign is reversed (add the offset instead of subtracting). Test: check which convention gives a window that contains the expected local-midnight rows. Sydney sales near local midnight should fall in the window; the boundary rows will show it.
- **H3 (low):** Float drift in `sum_amounts` contributes cents-level error. Test: compare `awk` sum with integer-cents sum over the same rows. Likely negligible given the WARN values.

## Open questions

- Is the till total for Sydney 2026-12-03 known? It was not in the repo, so I could not compare the fixed number against it.
- Does LON (offset 0) and NYC (-18000) show the same bug? With offset 0 the bug is invisible for LON; NYC should be off by 5h. Not checked in detail.
- Why does `logs/report.log` contain a `tz_offset=` field that `bin/report.sh` does not print? Possibly a different runner. Not investigated.
- Whether `day` is always given as UTC midnight (the comment at `bin/report.sh:2` says so) or sometimes as local midnight. Assumed UTC midnight.

## Where to look first

1. `lib/window.sh:3-9`: the offset is read and ignored. Apply it to `start`.
2. `bin/report.sh:7-13`: the caller, the stderr window line, and the sum pipeline. No change expected here.
3. `logs/report.log:1212-1214`: the evidence for the bad window and total.
4. `data/stores.tsv:1`: the SYD offset value and sign.

## Not examined

- `.git` history: not checked for when `window.sh` lost the offset use. Could show the regression commit.
- Full `logs/report.log` (139 KB): only the SYD lines and the sum WARN lines were checked. Other stores' totals and any other errors were not reviewed.
- `data/sales.tsv` boundary rows: not summed by hand; the fixed total has not been computed.
- No files in the repo were changed. No commands were run beyond search and read.
