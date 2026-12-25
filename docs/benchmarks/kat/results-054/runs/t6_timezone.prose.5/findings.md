# Findings

## Summary
The report uses the UTC day window for every store and ignores each store's timezone offset, so stores away from UTC (SYD, NYC) get the wrong [start, end) window. The root cause is in `lib/window.sh` `day_window`: it reads the offset but never applies it. The "rounding" theory is not the cause; the float drift in the log is around 1e-3 and the sum is only rounded once at the end.

## Observations (most important first)

1. `lib/window.sh:4` reads the offset but it is never used afterwards:
   `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
2. `lib/window.sh:6-7` sets the window to the UTC day, not the store's local day:
   `  start=$2`
   `  end=$(( $2 + 86400 ))`
   So the window is `[utc_midnight, utc_midnight + 86400)` regardless of store. Correct local-day window is `[utc_midnight - offset, utc_midnight - offset + 86400)`, because `data/stores.tsv` stores offset in seconds east of UTC (SYD `39600` = UTC+11; NYC `-18000`).
3. `README.md:4` documents the intended behaviour: "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." The code does not implement that.
4. `data/stores.tsv:1` `SYD	39600` and `data/stores.tsv:3` `NYC	-18000` — the offsets that are ignored. LON (`0`) is unaffected, which fits the report only being wrong for some stores.
5. `logs/report.log:1212` shows the bug in the run:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   The logged `tz_offset=39600` is present, but `start` equals 1796256000 = 2026-12-03T00:00:00Z, i.e. the offset was not applied. Expected start for SYD local 2026-12-03 is 1796256000 - 39600 = 1796216400 (2026-12-02T13:00Z).
6. `logs/report.log:1214` `1796258697 INFO  report  SYD rows=48 total=141236.17` — the wrong total produced from that window.
7. `logs/report.log:1654` `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000` — same bug for NYC.
8. `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and `lib/sum.sh:4` `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. Rounding is one `%.2f` at the end; the `WARN sum float drift` lines (e.g. `logs/report.log:13`, `logs/report.log:44`) are around 0.0001–0.0009, so rounding does not explain a "far below" total.
9. `bin/report.sh:9` `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")` and `bin/report.sh:12` filter `$1 >= a && $1 < b` — the caller correctly uses start/end from `day_window`, so fixing `day_window` alone should fix the report. `bin/report.sh:2` comment says "the day given as its UTC midnight", which matches the arg passed in.

## Hypotheses
- **Main (strong):** fix `lib/window.sh` so that `start = utc_midnight - offset` and `end = start + 86400`, using the offset already read on line 4 (with `: "${offset:=0}"` default kept). Test: for SYD day 1796256000, window should be [1796216400, 1796302800). Using `data/sales.tsv` directly with awk, the current window `[1796256000,1796342400)` gives 48 SYD rows totalling 2106.81; the offset-corrected window `[1796216400,1796302800)` gives 48 rows totalling 2192.90. Row counts are equal in this file, so the difference is in which rows are included, not in how many.
- Sign convention to confirm: positive offset = east of UTC, so local midnight is UTC midnight minus offset. This is consistent with SYD = UTC+11 (December is AEDT).
- Possibly watch for DST, but offsets in `stores.tsv` are fixed seconds; no DST handling is expected from the README.

## Open questions
- **Data mismatch:** the log reports `SYD rows=48 total=141236.17`, but `data/sales.tsv` over the same current window gives total 2106.81 (48 rows). The partial sums in the log (tens of thousands per store) do not match this file's amounts (typically tens per row). So the log was probably produced from a different sales file (e.g. the `SALES` env override in `bin/report.sh:8`) or from a different data set. Not settled; the next agent should check whether the test expects the file's data or the log's.
- Whether the report's "day" argument should always be the UTC midnight, or whether callers ever pass a local midnight. README says UTC midnight, so the fix assumes that.
- Finance's "cents" concern: the log and code show no evidence the rounding is wrong; not verified beyond reading the code.

## Where to look first
- `lib/window.sh` lines 4–8 — the bug; apply the offset here.
- `bin/report.sh` lines 8–13 — caller; no change expected, but confirm the window prints and totals after the fix (`window store=... start=... end=...` on stderr).
- `data/stores.tsv` — offset source and sign convention.
- `README.md` lines 3–5 — intended behaviour.
- `logs/report.log` lines 1212–1214 and 1654 — evidence of the wrong window.

## Not examined
- `.git` history beyond the single commit: `git log` required approval and was refused; `.git/logs/HEAD` shows only one commit (`a81fc38 task t6_timezone`), so there is no earlier version to compare.
- `data/sales.tsv` beyond the SYD rows and a 15-line sample; no check of other stores' totals or of LON/NYC windows against the file.
- `logs/report.log` apart from the grep/limit slices above (≈139 KB); I did not scan every line for other anomalies, only the window, SYD, NYC, and WARN/sum lines.
- No code was run through `bin/report.sh` itself (running it would have needed commands outside the allowed list). The awk comparisons above used the same filter logic as `bin/report.sh:12`.
