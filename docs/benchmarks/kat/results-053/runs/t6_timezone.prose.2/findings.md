# Findings: Sydney daily total wrong (2026-12-03)

## Summary
The window helper ignores the store's UTC offset. `day_window` reads `offset` from `data/stores.tsv` and then never uses it, so every store (SYD included) gets the UTC day `[midnight, midnight+86400)` instead of its local day. For SYD (offset 39600 = UTC+11) this shifts the window 11 hours, so the sales that belong to Sydney's local 2026-12-03 are cut off or attributed to the wrong day. The float-rounding theory looks weak: the drift warnings are below 0.001 per partial sum.

## Observations
1. **Offset is read but discarded** — `lib/window.sh:4-8`:
   - `:4` `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `:5` `: "${offset:=0}"`
   - `:6` `start=$2`
   - `:7` `end=$(( $2 + 86400 ))`
   - No line adds `$offset` to `start` or `end`. The README (`README.md:4`) says "A store's day runs from its local midnight to the next one", so the code contradicts the documented behaviour.
2. **Stores offsets** — `data/stores.tsv`: `SYD	39600`, `LON	0`, `NYC	-18000`. LON has offset 0, so it is unaffected; that's consistent with "some stores" being wrong.
3. **Log shows the UTC window used for SYD** — `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   The log itself records `tz_offset=39600`, but start=1796256000 is exactly 2026-12-03 00:00 UTC (checked: 1767225600 + 336*86400). The correct local window for SYD would be start=1796216400, end=1796302800 (the UTC window shifted back by 39600).
4. **Same pattern for NYC** — `logs/report.log:1654`: `window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`. NYC is wrong too (shifted by +5h), just less visibly.
5. **Total for SYD in the log** — `logs/report.log:1214`: `SYD rows=48 total=141236.17`. Note the magnitude is odd (see Open questions).
6. **Rounding is only once, at the end, but drift is negligible** — `lib/sum.sh:2`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` `lib/sum.sh:4`: `awk '{ s += $1 } END { printf "%.2f\n", s }'`. The WARN lines (e.g. `logs/report.log:1205`, `float drift 0.000717`) are sub-cent, so rounding does not explain a "far below" total.
7. **Filter in report** — `bin/report.sh:12`: `awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts`. The filter itself is fine; it just receives the wrong `start`/`end`.
8. **report.sh passes the UTC midnight straight through** — `bin/report.sh:9`: `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`. The offset file path is passed, so the fix can use it without changing the call site.

## Hypotheses
- **H1 (main, strong):** `lib/window.sh` never applies `offset`. Fix: `start=$(( $2 - offset ))`, `end=$(( $2 - offset + 86400 ))` (sign convention: stores.tsv gives seconds east of UTC, so local midnight = UTC midnight − offset). Verify: SYD window for 2026-12-03 should be `1796216400 1796302800`; LON unchanged; NYC should be `1796273200 1796359200`.
  - Test: run `sh bin/report.sh SYD 1796256000` before and after; the window line on stderr should change. Compare the total with a manual awk sum over `data/sales.tsv` for the local window.
- **H2 (secondary, unlikely):** rounding. Would only matter if many tiny amounts; sub-cent drift makes this improbable as the cause of a large gap.
- **H3:** `day_window` also receives `$3` (stores path) as the file argument; if the stores file is missing `offset` becomes empty and defaults to 0 silently — a silent-failure risk, not the current bug (SYD row exists).

## Open questions
- **Magnitude mismatch:** the log says `SYD rows=48 total=141236.17`, but `data/sales.tsv` amounts look like 8–52 per row; 48 rows would total a few thousand, not 141k. Either the log comes from a different dataset/run or the total is inflated. Not resolved. Need to recompute the SYD total directly from `data/sales.tsv` with the corrected window and compare with the till figure (not in the repo).
- Do the sales timestamps in `data/sales.tsv` cover 2026-12-03? Sampled rows (e.g. `1796084774`, `1796087448`) fall outside the 1796256000–1796342400 window, so the real window may be empty for SYD. Not checked fully.
- Whether the `sales.tsv` used for last night's run (`SALES` env var, default `data/sales.tsv`) is the same file the report reads.

## Where to look first
- `lib/window.sh` — lines 4–8; the offset is computed but unused. This is where the fix belongs.
- `bin/report.sh` — line 9 and line 12; the caller and the filter. No change expected here.
- `data/stores.tsv` — offset source; check units (seconds) and sign convention.
- `README.md` — line 4 states the intended local-midnight behaviour; use it as the spec.
- `logs/report.log` — lines 1212, 1214, 1654.

## Not examined
- Did not inspect `.git` history for when `window.sh` changed (`git log -p lib/window.sh`) — might show the offset line was removed in a recent commit (only commit visible: b206fee "task t6_timezone").
- Did not run any scripts (headless; only read/search tools used). No tests executed; no repository files changed.
- Did not verify the full set of ~247 SYD log entries or per-row sums; only the summary lines.
- Did not compare to the till figure (not in repo).
