# Findings

- **Summary:** The bug is a timezone one, not rounding. `day_window` reads the store's UTC offset but never applies it, so every store's "day" is the UTC day. Fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh` (lines 4-8): the offset is looked up and then ignored:
   - `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
   Expected local-midnight window: `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`. Offset is seconds east of UTC (README: "offset from UTC in seconds"), so local midnight = UTC midnight − offset.
2. `data/stores.tsv`: `SYD	39600`, `LON	0`, `NYC	-18000`. LON has offset 0, so it is unaffected. SYD (+11h) and NYC (−5h) get the wrong window.
3. `logs/report.log:1212`: `window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. Start is the plain UTC midnight even though the offset 39600 is logged. This confirms the offset is not applied.
4. I ran `sh bin/report.sh SYD 1796256000`. It prints `SYD 2106.81` (UTC-day window). With the window shifted by the offset (start=1796256000-39600, end=start+86400) an awk check gives 48 rows, 2192.90. Both windows hold 48 rows in the local data, but the sums differ, so rows at the window edges move in and out. The local data/sales.tsv is evidently not the data behind the log's total (`logs/report.log:1214`: `SYD rows=48 total=141236.17`). Treat the numbers as illustrative; the mechanism is what matters.
5. Rounding is a red herring. `lib/sum.sh` has `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and the log has `WARN  sum     float drift 0.000477 in partial (rounded at end)`. Drift is ~0.0005, far too small to explain a large shortfall. These lines are noise.
6. `bin/report.sh` takes the day as a UTC-midnight epoch (`day=${2:?utc midnight epoch}`) and passes it to `day_window`. It writes the `window ...` line to stderr, which is handy for verifying.

## Hypotheses
- Proven by reading the code: the offset is unused. Test after the fix: `sh bin/report.sh SYD 1796256000` should log `start=1796216400 end=1796302800`, and LON should be unchanged.
- Sydney's shortfall: the UTC-day window covers local 11:00 on 12-03 to 11:00 on 12-04, so it misses the first 11 hours of Sydney's day and adds the next day's morning. I have not matched this against the till figure, which I don't have.

## Open questions
- Whether the log's totals (141236.17) come from a different dataset than `data/sales.tsv`; they are far larger than the local data would give.
- Whether the offset should be per-date (DST). stores.tsv has one fixed offset per store, and 2026-12-03 is Australian summer time (+11), so the fixed value is right for this date. A DST-aware design is out of scope unless asked.

## Where to look first
- `lib/window.sh`: the fix (apply `offset` to start/end).
- `bin/report.sh`: only to confirm that the day argument is UTC midnight. No change is needed there.

## Not examined
- `lib/sum.sh` beyond reading it (it is fine for this problem; rounding at the end is adequate for cent values).
- The bulk of `logs/report.log` (etl/page-render noise).
- Whether boundary timestamps exist in the data at exact local midnight (the `[start, end)` handling in report.sh looks right).
