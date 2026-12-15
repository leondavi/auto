# Findings

**Summary:** The cause is not rounding. `day_window` in `lib/window.sh` reads each store's UTC offset but never applies it, so every store gets the UTC day as its window. Sydney (+11h) is the most wrong, and NYC (-5h) is also wrong. LON (offset 0) is unaffected. I did not run anything. The conclusion comes from reading the code and the log.

## Observations
1. `lib/window.sh:4-8` computes the offset and then ignores it:
   - `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
   - `start` and `end` come only from `$2`, the UTC midnight. `offset` is not used after line 5.
2. `logs/report.log:1212` shows the window used for SYD on 2026-12-03:
   - `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   - The window starts at exactly the UTC midnight (1796256000) even though `tz_offset=39600`.
   - The correct SYD window is `[1796256000-39600, 1796342400-39600)`, which is `[1796216400, 1796302800)`.
   - The SYD local day is therefore 11h earlier than the window used. The report misses the first 11h of Sydney's local day and includes 11h of the next local day's UTC span. That is a large shortfall, not a cents-level error.
3. `logs/report.log:1654` shows the same for NYC:
   - `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`
   - The offset is not applied for NYC either.
4. `bin/report.sh:9-10` consumes the window:
   - `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`
   - `start=$1 end=$2`
   - `bin/report.sh:12` filters with `$2 == s && $1 >= a && $1 < b`. The filter itself is fine, since the range is half-open and matches the README.
5. `data/stores.tsv:1-3` holds the offsets in seconds:
   - `SYD	39600`
   - `LON	0`
   - `NYC	-18000`
6. `README.md:4` states the intended behaviour:
   - "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds."
7. Rounding is a red herring.
   - `lib/sum.sh:2` has the comment `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   - `lib/sum.sh:4` is `  awk '{ s += $1 } END { printf "%.2f\n", s }'`.
   - The log is full of WARN lines such as `logs/report.log:13`: `1796256323 WARN  sum     float drift 0.000477 in partial (rounded at end)`. The drift values are below 0.001, so they cannot explain a total that is "far below" the till.
   - The sampled drift lines were all in the 1e-6 to 1e-3 range, and I did not check every one.
8. Data seen: `data/sales.tsv:1` is `1796084774	SYD	52.38`. The format is `<unix-seconds> <store> <amount>`.

## Hypotheses
- Confirmed by reading the code: the fix belongs in `day_window`.
  - Local midnight in UTC epoch is `start = $2 - offset`, and `end = start + 86400`.
  - Check the sign: SYD is +11h, so its local midnight is earlier in UTC, which means subtract.
  - Test: run `sh bin/report.sh SYD 1796256000` before and after the fix. stderr should show `start=1796216400 end=1796302800`.
  - Then compare the SYD total with a manual awk sum over `data/sales.tsv` for `$1>=1796216400 && $1<1796302800`.
  - Also check that LON is unchanged and that NYC is now `[1796274000, 1796360400)`.
- The `sum.sh` float rounding is a secondary, low-impact concern. It may be worth switching to integer cents, but it is not the cause of this report. Do not let it distract from the window fix.

## Open questions
- Whether the till's figure for SYD matches the corrected window exactly. I did not compute it.
- Whether the DST-free fixed offsets in `stores.tsv` are right. Sydney is on daylight time in December, so +11h is correct for 2026-12-03, but a fixed offset would be wrong for other dates. This is outside the reported bug.
- Where the log's `window store=... tz_offset=...` line is emitted. `bin/report.sh` only echoes `window store=$store start=$start end=$end` to stderr, so a different caller produced the log. No such caller is in the repo.
- `logs/report.log:1214` has the SYD total, `1796258697 INFO  report  SYD rows=48 total=141236.17`. I did not compare it with the corrected total, and the "rows=48" figure may be worth checking.

## Where to look first
1. `lib/window.sh`: the bug is here, at lines 4-8.
2. `bin/report.sh:9-12`: this is the only consumer of the window. It needs no change if `day_window` returns correct values.
3. `data/stores.tsv` and `data/sales.tsv`: use them to verify the fix.
4. `lib/sum.sh`: optional rounding hardening only.

## Not examined
- `logs/report.log` was not read beyond its first 25 lines and the grep for WARN/window/SYD lines. It is large and mostly noise: etl lines, float-drift warnings and debug partial sums.
- I did not run `bin/report.sh` or any repro script. I did not compute the corrected totals.
- `.git` history is not examined. There is a single commit, `3ab66a7 task t6_timezone`.
