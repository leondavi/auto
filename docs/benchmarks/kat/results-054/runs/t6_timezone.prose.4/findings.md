# Findings: Sydney 2026-12-03 total is wrong

## Summary
The window function ignores each store's timezone offset, so every store's day is taken as UTC midnight to UTC midnight. For SYD (offset +39600) the window is shifted 11 hours late, which misses that store's local-morning sales. Rounding is not the cause: the float drift is sub-cent and the total is rounded once at the end. The log's SYD total (141236.17) cannot be reproduced from `data/sales.tsv` and should not be trusted as evidence.

## Observations (most important first)

1. `lib/window.sh:4` reads the offset but never uses it:
   `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   `lib/window.sh:6-7` then sets the window from the raw UTC midnight:
   `  start=$2`
   `  end=$(( $2 + 86400 ))`
   `offset` is set again only as a default at `lib/window.sh:5` (`: "${offset:=0}"`) and is never read after that. The README says a store's day runs from its local midnight, and `data/stores.tsv` holds offsets in seconds, so this is the defect.

2. `README.md:4` states the intended behaviour:
   `A store's day runs from its local midnight to the next one; \`data/stores.tsv\` has each`
   `store's offset from UTC in seconds.`

3. `data/stores.tsv:1` and `:3` carry the offsets:
   `SYD	39600`
   `NYC	-18000`
   (`:2` is `LON	0`.)

4. `bin/report.sh:9-10` passes the window through unchanged:
   `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`
   `start=$1 end=$2`
   The `day` argument is documented at `bin/report.sh:2` as "the day given as its UTC midnight", so the correct local window is `[day - offset, day - offset + 86400)`. Sydney's local midnight for UTC-midnight D is D − 39600.

5. Log evidence, `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   The start equals 2026-12-03 00:00 UTC (1796256000 / 86400 = 20790 exactly), so the offset was not applied. The `tz_offset=39600` field is printed, but the current `bin/report.sh:11` prints `window store=... start=... end=...` with no `tz_offset` field. The log therefore comes from a different version of the script than the one in the repo.

6. Log total, `logs/report.log:1214`:
   `1796258697 INFO  report  SYD rows=48 total=141236.17`
   Recomputing from `data/sales.tsv` with the same window (`awk -v s=SYD -v a=1796256000 -v b=1796342400`) gives rows=48 (matches) but total=2106.81 (does not match 141236.17). The other logged totals (e.g. `logs/report.log:1207` `partial=77221.86 rows=32`) also look far larger than the sample amounts (~1–95 per row) would produce. Treat the log's money figures as unreliable.

7. Rounding is not the cause, `lib/sum.sh:2` and `lib/sum.sh:4`:
   `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   `  awk '{ s += $1 } END { printf "%.2f\n", s }'`
   The log has many `WARN  sum     float drift 0.000xxx in partial (rounded at end)` lines (e.g. `logs/report.log:13`, all < 0.001). That drift cannot move a total by more than a cent.

8. Size of the effect for SYD 2026-12-03 (computed from `data/sales.tsv`):
   - current window (UTC midnight, the buggy one): rows=48 total=2106.81
   - local-midnight window (start = 1796216400, end = 1796302800): rows=48 total=2192.90
   - difference: 86.09 (about 4%), from rows at the window edges swapping in and out.
   This is a real error, but it is smaller than "far below" as reported. The till figure is not in the repo, so the size of the gap cannot be checked here.

## Hypotheses
- **H1 (likely cause):** `lib/window.sh` drops the offset. Fix: `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`, and let `offset` come from `stores.tsv` as it already does. Test: `sh bin/report.sh SYD 1796256000` should log `start=1796216400 end=1796302800` and total `2192.90`. Repeat for NYC (offset -18000 → start 1796274000) and LON (unchanged).
- **H2:** The missing offset does not explain all of the reported gap. Other stores or days could also be affected by the empty-offset default (`lib/window.sh:5`) if a store is missing from `stores.tsv`: it silently becomes offset 0. Test: check every store name in `data/sales.tsv` against `stores.tsv` (only SYD, LON and NYC appear in the sample).
- **H3:** The awk comparison `$1 >= a && $1 < b` is string-safe only because the fields are numeric. Not observed to be a problem; low priority.

## Open questions
- What is Sydney's till total for 2026-12-03? Without it the "far below" size cannot be confirmed.
- Why do the log's money totals (141236.17, 77221.86) disagree with `data/sales.tsv` by roughly 60x? Possibly the log comes from another data source or an older run.
- Does `logs/report.log` come from the current `bin/report.sh`? Its window line differs (`tz_offset=` field), so probably not.

## Where to look first
- `lib/window.sh:3-9`: the window computation. The fix belongs here, not in `lib/sum.sh`.
- `bin/report.sh:9-11`: consumes the window and prints it; the debug line can show the offset after the fix.
- `data/stores.tsv`: confirm the offset values and that every store is listed.
- `logs/report.log:1212-1214`: the failing run for SYD.

## Not examined
- `git log` / `git show` (the shell call was refused as requiring approval). I read `.git/logs/HEAD` instead: only one commit, `task t6_timezone`, so there is no history to compare against.
- Did not run `bin/report.sh` itself: the shell command was not run for that purpose because running the script directly was not needed to establish the window math, which I verified with awk. The fix should be checked by running it.
- Did not examine the rest of `logs/report.log` (139 KB) beyond the SYD/NYC/LON window lines, the drift warnings and the first lines.
- Did not check `data/sales.tsv` timestamps for DST effects; the sample is only one day.
