# Findings: Sydney daily total wrong (2026-12-03)

## Summary
The cause is a timezone bug, not rounding. `day_window` in `lib/window.sh` computes the store's day from the UTC midnight and never applies the store's offset from `data/stores.tsv`, so SYD (+39600 s) is summed over the UTC day instead of its local day. The rounding concern (float drift about 0.0001 to 0.0009 per partial) is real but far too small to explain a "far below" total. No repo file has been changed.

## Observations

1. `lib/window.sh:4-5` looks up the offset and then discards it:
   - `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `: "${offset:=0}"`
2. `lib/window.sh:6-8` builds the window from the UTC midnight only, with no offset:
   - `start=$2`
   - `end=$(( $2 + 86400 ))`
3. `lib/window.sh:2` documents the intended contract as `day_window <store> <utc-midnight> <stores.tsv>`. The README (`README.md:4`) says "A store's day runs from its local midnight to the next one", which the code does not do.
4. `data/stores.tsv:1` has the Sydney offset: `SYD	39600` (UTC+11). The local midnight for 2026-12-03 is therefore 1796256000 - 39600 = 1796216400, and the local window is [1796216400, 1796302800). The code uses [1796256000, 1796342400), which is shifted 11 hours late.
5. `bin/report.sh:9-10` passes the result straight through (`set -- $(day_window ...)`; `start=$1 end=$2`), and `bin/report.sh:12` filters with `$1 >= a && $1 < b`. So the bug propagates unchanged from `day_window`.
6. `lib/sum.sh:2-4`: the TODO and the summing line:
   - `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   - `awk '{ s += $1 } END { printf "%.2f\n", s }'`
7. Sales data check (run by me with awk against `data/sales.tsv`): for SYD, the local window [1796216400, 1796302800) totals **2192.90** over the matching rows, and the UTC window [1796256000, 1796342400) totals **2106.81**. The difference is about 86 units, which shows the window choice matters materially. The 144 SYD rows are the only SYD rows in the file.
8. `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The start and end are the UTC-midnight window, confirming the bug in the last run. The `tz_offset=39600` field is printed here, but the current `bin/report.sh` and `lib/window.sh` do not print any tz_offset, so the log may come from a different script version.
9. `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`. This total does not match my awk sum of `data/sales.tsv` (2106.81 for the same window, and 144 rows in total). See Open questions.
10. Rounding noise in the log: lines such as `logs/report.log:13` (`float drift 0.000477 in partial`), `:28` (`0.000344`) and `:44` (`0.000823`) are about 1e-4 to 1e-3. They are not sufficient to explain any visible discrepancy. The `sum_amounts` summing is still float addition, so a fix could use integer cents, but that is secondary.

## Hypotheses

- **H1 (most likely, primary):** `day_window` ignores the offset. Fix: compute `start=$(( $2 - offset ))` (sign convention: positive offset = east of UTC, so local midnight is `utc_midnight - offset`), then `end=$(( start + 86400 ))`. Also drop the `: "${offset:=0}"` default's silent fallback, or at least keep it, but make a missing store an error. Test: for SYD 2026-12-03 the window should be [1796216400, 1796302800); for LON (offset 0) output must not change; for NYC (offset -18000) the window should be [1796274000, 1796360400).
- **H2 (minor):** the float sum in `lib/sum.sh` causes sub-cent error. Test: compare the awk float total against an integer-cents total for each store. It is unlikely to be the reported problem.
- **H3 (unverified):** the log's `total=141236.17` came from a different `SALES` file or an older script. Test: run `SALES=... sh bin/report.sh SYD 1796256000` and compare against the log, or check git history of `lib/window.sh` (see Not examined).

## Open questions

- Why does the log report `SYD rows=48 total=141236.17` when `data/sales.tsv` yields about 2106.81 for the same UTC window with far fewer rows? Either the run used a different `SALES` input, or the log is from another version. I could not settle which.
- Whether the correct sign convention for the offset is `utc - offset` (as above) is inferred from `+39600` = UTC+11 and from the README's "local midnight". Finance should confirm against the till's own day boundaries.
- Whether `report.sh` is expected to accept only the UTC-midnight epoch (per its usage line, `# ... the day given as its UTC midnight`) and convert it internally. The current design assumes yes.

## Where to look first

1. `lib/window.sh:6-8`: the window arithmetic, where the offset must be applied. This is the fix location.
2. `data/stores.tsv:1`: confirms the SYD offset sign and magnitude.
3. `bin/report.sh:9-12`: consumers of the window; no change needed there if `day_window` returns the right window, but the log message at line 11 should report the local window.
4. `lib/sum.sh:2-4`: only if finance still sees sub-cent differences after the window fix.
5. `logs/report.log:1212-1214`: the last run's evidence.

## Not examined

- git history: `git log -- lib/window.sh bin/report.sh` was refused in this headless run (requires approval), so I could not tell whether the offset line was removed in a recent commit. That would help explain H3.
- `data/sales.tsv` beyond the SYD rows and the first 40 lines: I did not verify that all timestamps are unique or that there are no duplicate or out-of-order rows.
- The rest of `logs/report.log` (about 139 KB): I searched for SYD and window lines and read only the first 60 lines and lines 1205-1218. I did not scan for other stores' window errors or for ETL warnings that could affect totals.
- `lib/window.sh` for an unknown store: an empty offset falls back to 0 silently; I did not test how that affects output.
- The `tz_offset` field in the log: I did not find which tool emits it.
