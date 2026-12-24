# Findings for the next agent

## Summary
The day window ignores each store's timezone offset. `day_window` computes `offset` from `data/stores.tsv` and then never uses it, so every store is summed over the UTC day, not its local day. Sydney (+39600 s) is off by 11 hours. The rounding suspicion looks like a red herring: the float drift in the log is under 0.001 per partial sum.

## Observations
1. `lib/window.sh:4` — `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`: the offset is looked up.
2. `lib/window.sh:5` — `  : "${offset:=0}"`: default only, no further use.
3. `lib/window.sh:6-7` — `  start=$2` / `  end=$(( $2 + 86400 ))`: the window is the UTC day `[utc_midnight, utc_midnight+86400)`. `offset` is never applied. This is the core bug.
4. `lib/window.sh:8` — `  echo "$start $end"`: no offset in output, and `bin/report.sh:11` prints the window to stderr without any offset.
5. `bin/report.sh:7` — `store=${1:?store} day=${2:?utc midnight epoch}`: the day arg is documented as UTC midnight.
6. `bin/report.sh:9` — `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`: the window comes only from `day_window`.
7. `bin/report.sh:12` — `total=$(awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts)`: the filter uses only the window; no per-store offset.
8. `README.md:4` — "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." The README contract says the window should be local, so the code violates it.
9. `data/stores.tsv:1` — `SYD	39600`. Sydney local midnight for the UTC-midnight epoch D is `D - 39600`, so the correct window is `[D - 39600, D - 39600 + 86400)`. The current code uses `[D, D + 86400)`.
10. `lib/sum.sh:2` — `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` The rounding concern is noted here.
11. `lib/sum.sh:4` — `  awk '{ s += $1 } END { printf "%.2f\n", s }'`: the sum uses double floats and rounds once at the end. For cents amounts this is fine for practical purposes.
12. `logs/report.log:1212` — `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The log shows the start is exactly UTC midnight of 2026-12-03 (1796256000), with `tz_offset=39600` printed but not applied. This line does not match the current `bin/report.sh` stderr format (`window store=... start=... end=...`, no `tz_offset`), so the log was likely produced by a different version of the code.
13. `logs/report.log:1214` — `1796258697 INFO  report  SYD rows=48 total=141236.17`: the SYD total from last night's run.
14. `logs/report.log:1654` — `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`: NYC also uses the UTC window, with its offset ignored.
15. `logs/report.log` (drift warnings, e.g. line 13 `WARN  sum     float drift 0.000477 in partial (rounded at end)`, line 1205 `float drift 0.000717`): every drift warning is below 0.001 and the partials are in the thousands, so float rounding cannot explain a total that is "far below". The report's own "rounded at end" message confirms this.

## Hypotheses
- **H1 (main, strong):** `day_window` drops the offset. Fix: `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`, and make sure `offset` is numeric (`offset=${offset:-0}` is already there; sign convention: offset is seconds east of UTC, so local midnight = UTC midnight − offset). Test: for SYD, `sh bin/report.sh SYD 1796256000` should use `start=1796216400 end=1796302800`. Compare the SYD total against sales rows in that range vs. the current 48-row total.
- **H2 (minor, not the main cause):** float sum drift. Test: compute the totals with integer cents (e.g. multiply by 100 and round) and check whether any store's total changes by more than 0.01. Expect no material change.
- **H3 (to check):** the log's `tz_offset=` field suggests a different script version ran last night. The live code may already differ from what produced the log. Check `git log -p` for `lib/window.sh`.

## Open questions
- Is the day argument always UTC midnight of the calendar date, or is it sometimes already local? The README says the input is a day and the code comment says "utc midnight epoch", so the code comment is taken as authoritative. Confirm with the team.
- The sales file has no rows I could confirm for the window `[1796216400, 1796302800)`. My `grep` for `^17962[0-9]{5} ` returned zero matches, so the sales timestamps may cluster in a different range. Epoch-to-date arithmetic in this report is my own (2026-12-03 00:00 UTC = 1796256000; the log's `start=` value agrees). I did not verify the sales-row distribution by date.
- Whether the "far below" SYD total is entirely the offset bug, or also includes data-quality issues (e.g. duplicate or missing rows in `data/sales.tsv`). Not checked.
- Whether the log's `tz_offset` line came from a previous version of `window.sh` that did apply the offset.

## Where to look first
- `lib/window.sh:3-9` — the function where the offset is computed and then discarded. This is where the fix belongs (not in `bin/report.sh`, which just consumes the window).
- `bin/report.sh:9-12` — consumes the window; no change is needed here if `day_window` returns the correct local window.
- `data/stores.tsv:1-3` — offsets: SYD 39600, LON 0, NYC -18000.
- `README.md:4-5` — the intended contract (local day).
- `logs/report.log:1212-1214` and `1654` — last night's window and totals; use them as the before-fix reference.

## Not examined
- `data/sales.tsv` as a whole: only the first 40 rows were read. I did not check row dates, duplicates, or currency/amount formatting beyond the first rows.
- `logs/report.log` beyond the grep hits and the first 60 lines: the other store totals and any errors were not reviewed in full.
- `.git` history: not inspected. The `git log` check is left to the next agent (H3).
- `lib/sum.sh` rounding beyond the single-line read.
- No code was run: the environment limited me to reads and greps, and I did not execute `bin/report.sh` to reproduce the SYD total.
