# Findings

## Summary
The wrong totals are a time-window bug, not rounding. `lib/window.sh` reads each store's UTC offset from `data/stores.tsv` but never uses it, so every store's "day" is the UTC day. For SYD (offset +39600 = UTC+11) the window misses the store's first 11 local hours of the day and picks up the last 11 hours of the next local day. Rounding (`lib/sum.sh`) is a real but tiny side issue (drift ~0.0005 per partial).

Note: the store code is `SYD` in the data and log, not "Sydney".

## Observations
1. `lib/window.sh:4` — `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` reads the offset, and `lib/window.sh:5` — `  : "${offset:=0}"` only defaults it. The offset is never referenced again.
2. `lib/window.sh:6-7` — `  start=$2` and `  end=$(( $2 + 86400 ))` — the window is the UTC day, ignoring `$offset`. The README (`README.md:4`) says a store's day runs from its *local* midnight, so this contradicts the spec.
3. `lib/window.sh:8` — `  echo "$start $end"` — returns the UTC window to `bin/report.sh:9`.
4. `logs/report.log:1212` — `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600` — confirms the window for SYD is exactly UTC midnight to UTC midnight (1796256000 = 2026-12-03T00:00Z), while the same line reports tz_offset=39600.
5. `logs/report.log:1214` — `1796258697 INFO  report  SYD rows=48 total=141236.17` — the SYD total produced by that wrong window.
6. `logs/report.log:1654` — `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000` — NYC has the same problem (offset -18000 ignored), so every non-zero-offset store is affected. LON (offset 0) is correct by accident.
7. `data/stores.tsv:1` — `SYD	39600`; `data/stores.tsv:3` — `NYC	-18000`; `data/stores.tsv:2` — `LON	0`.
8. `lib/sum.sh:2` — `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and `lib/sum.sh:4` — `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. Float accumulation is done in awk doubles; the log shows drift of 0.0002–0.0008 per partial (e.g. `logs/report.log:13` — `float drift 0.000477 in partial (rounded at end)`). This is far too small to explain a "far below" total.
9. `bin/report.sh:7` — `store=${1:?store} day=${2:?utc midnight epoch}` — the day argument is documented as UTC midnight; the fix must convert it to the store's local midnight.

## Hypotheses
- **Primary (strong):** `day_window` should compute `start = day_epoch - offset` and `end = start + 86400`, using the offset it already reads. For SYD, Dec 3 local midnight = 1796256000 - 39600 = 1796216400; end = 1796302800. Testable: re-run `sh bin/report.sh SYD 1796256000` after the change; the stderr `window` line should show start=1796216400 end=1796302800, and the total should change. Also check that the `$offset` empty-string case (store not in stores.tsv) is handled deliberately — currently it silently defaults to 0 via line 5.
- **Secondary (weak):** rounding. Summing with awk doubles then `%.2f` could in principle differ by a cent on some rows, but the observed drift is < 0.001 and cannot explain a large gap. Testable: sum amounts in integer cents (e.g. `awk '{ c += round($1*100) } END { printf "%.2f\n", c/100 }'`) and compare totals; expect differences of at most a few cents.

## Open questions
- What total does the store's own till show for SYD on 2026-12-03? Not in the repo, so the "correct" figure is unverified. The fix should be checked against that number.
- Whether `sales.tsv` timestamps are UTC unix seconds (assumed; the README says `<unix-seconds>`). If they are local, the window fix would be wrong. Not checked against any till data.
- Whether `report.sh` is invoked elsewhere with a non-midnight epoch or with per-store loops (`logs/report.log` shows "rendering page" lines, so there is a driver not in this repo listing). Not found in the file list.

## Where to look first
- `lib/window.sh` lines 4–8: the core bug. The offset is read at line 4 and dropped; the fix belongs here, not in `sum.sh` or `report.sh`.
- `bin/report.sh` lines 9–12: consumes the window; should need no change if `day_window` returns the corrected local window. Its `awk` filter (`$1 >= a && $1 < b`) is fine for integer epochs.
- `README.md` lines 3–5: the spec that says the day is local midnight to next local midnight.
- `data/stores.tsv`: offsets are in seconds, sign convention is local = UTC + offset (SYD +39600 is UTC+11). Confirm the sign convention with the store's till or the README before relying on it.

## Not examined
- Git history: `git log -p` was refused (needs approval), so I could not see when the offset line was added or dropped.
- `data/sales.tsv` beyond its first four rows and the 144 SYD occurrences: I did not verify timestamp ranges or whether any rows are duplicated or in a different time base.
- `logs/report.log` beyond the SYD and NYC window lines and the first ~30 sum lines: I did not check whether other stores (other than SYD/NYC/LON) show the same window bug, or whether any run errored.
- No code was executed; all findings are from reading files. I did not run `sh bin/report.sh` (no approval path was needed for reading, but I chose not to change state).
