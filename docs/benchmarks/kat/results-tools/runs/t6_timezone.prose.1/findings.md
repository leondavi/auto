# Findings: daily sales report wrong for some stores (attempt 2)

## Summary
The bug is in `lib/window.sh`: `day_window` reads each store's UTC offset from `data/stores.tsv` (line 4) and then never uses it, so every store's day is the UTC day. Sydney (+39600) is therefore windowed 11 hours late and misses about 11 hours of its own sales. The rounding TODO is not the cause. The log total for SYD (141236.17) cannot be reproduced from `data/sales.tsv` (which gives 2106.81 for the same UTC window), so the log comes from a different data source and is not a usable reference for the "correct" figure.

## Observations (verified this attempt)

1. **Offset is read, then dropped.** `lib/window.sh:4-7`:
   - `lib/window.sh:4`: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `lib/window.sh:5`: `  : "${offset:=0}"`
   - `lib/window.sh:6`: `  start=$2`
   - `lib/window.sh:7`: `  end=$(( $2 + 86400 ))`
   `offset` never appears in the start or end arithmetic.

2. **Reproduced.** I ran `sh bin/report.sh SYD 1796256000` (read-only, no repo changes). Output: stderr `window store=SYD start=1796256000 end=1796342400`, stdout `SYD 2106.81`. That is the UTC-day window, so the bug reproduces.

3. **Correct windows (computed by hand, checked with awk).** Local midnight = UTC midnight − offset (README:4 says a store's day starts at its local midnight; SYD offset +39600 = UTC+11).
   - SYD 2026-12-03: start `1796216400` (2026-12-02 13:00 UTC), end `1796302800`. `awk` sum over `data/sales.tsv`: **n=48, total=2192.90** (current UTC window gives n=48, total=2106.81).
   - NYC 2026-12-03: start `1796274000` (= 1796256000 + 18000), end `1796360400`. `awk` sum: **n=38, total=2225.52**. (The current NYC window is `1796256000`–`1796342400`.)
   - LON: offset 0, unaffected.

4. **Window call site.** `bin/report.sh:9-12`:
   - `bin/report.sh:9`: `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`
   - `bin/report.sh:11`: `echo "window store=$store start=$start end=$end" >&2`
   - `bin/report.sh:12`: `total=$(awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts)`
   The filter (half-open, store on `$2`) is correct. Only the window values are wrong.

5. **Log window lines show the same bug.** `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. `logs/report.log:1654`: `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`. The offset is logged but not applied.

6. **Log total does not match the data file.** `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`.
   - Row count matches the file (48 rows in the UTC window), but the total is ~67× the file's 2106.81.
   - Per-row scale differs: the log's partial sums (e.g. `logs/report.log:1215` `partial=12696.95 rows=39`, `logs/report.log:1207` `partial=77221.86 rows=32`) average about 300–2400 per row. `data/sales.tsv` amounts are all between 5 and 95 (max ~94.75). So the log was produced from amounts of a different scale or source.
   - The log's ETL row IDs run past 1216 (`logs/report.log:1216` `row=001216`), while `data/sales.tsv` has 432 lines. Different snapshot or source.
   - There is no NYC total line in the log (only the NYC window at line 1654).

7. **Rounding is not the cause.** `lib/sum.sh:2`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` `lib/sum.sh:4`: `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. The `WARN sum float drift` lines (e.g. `logs/report.log:13` `0.000477`, `logs/report.log:1217` `0.000163`) are below one-thousandth of a dollar. Rounding cannot explain a gap of hundreds of dollars.

8. **Git history.** `.git/logs/HEAD` has one entry: `d47e0d3 ... commit (initial): task t6_timezone`. There is no history showing when the offset line was dropped; the bug is in the initial commit.

## Hypotheses

- **H1 (primary, strong, reproduced):** `lib/window.sh` ignores `offset`. Fix in `day_window`: `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`. Test: `sh bin/report.sh SYD 1796256000` should print the window `start=1796216400 end=1796302800` and `SYD 2192.90`; `sh bin/report.sh NYC 1796256000` should give `start=1796274000` and `NYC 2225.52`; `sh bin/report.sh LON 1796256000` should be unchanged. Note the `offset` default `: "${offset:=0}"` at `lib/window.sh:5` should stay so LON still works.
- **H2 (follows from H1):** the fix moves each store's total to its local day. The "far below" SYD total the till shows is consistent with the UTC window missing ~11 hours of Sydney sales, but I have no till figure to compare with.
- **H3 (ruled out):** rounding. Drift is < 0.001 per partial.

## Open questions

- What figure is "the store's own till"? The log's SYD total (141236.17) does not reconcile with `data/sales.tsv` (2192.90 for the correct local day). Finance must confirm which data source is authoritative. Until then, the file's totals are the only reproducible numbers.
- Is `data/sales.tsv` the same snapshot as the one the nightly run used? The row counts match for SYD but the amounts do not.
- DST: `stores.tsv` uses fixed offsets. 2026-12-03 is inside Sydney AEDT (+11, matching 39600) and NYC EST (−18000). Other dates across DST changes will be off by an hour. Not tested; the fix does not handle this.

## Where to look first

1. `lib/window.sh:4-7`: offset computed and dropped. The fix belongs here.
2. `bin/report.sh:9-12`: consumes the window. No change needed if `day_window` is fixed. Line 11 prints the window to stderr, so it will show the corrected values.
3. `README.md:3-5`: documents the local-midnight contract the fix must match.
4. `data/stores.tsv:1-3`: offset sign convention (positive = ahead of UTC).
5. `logs/report.log:1212-1214` and `:1654`: evidence for the bug and the unreconciled total.

## Not examined

- Rest of `logs/report.log` (about 2400 lines). I used grep-style searches for `window`, `total=`, and `WARN`, and read the lines around the SYD and NYC windows. I did not check other lines for failed stores or other anomalies.
- The ETL source (`source=pos`) and how row IDs map to `data/sales.tsv`.
- Whether any other test or caller uses `day_window`. The repo has only `bin/report.sh` and the three lib/data files; no tests were found.
- No repository files were changed. `findings.md` is the only file written.
