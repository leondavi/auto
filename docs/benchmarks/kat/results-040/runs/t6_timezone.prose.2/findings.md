# Findings: Sydney daily total wrong (investigation only, no repo files changed)

## Summary
The likely root cause is a timezone bug in `lib/window.sh`: `day_window` reads each store's UTC offset but never applies it, so every store's day window is the UTC day instead of the store's local day. For SYD (offset +39600 s) the window starts 11 hours late and misses sales from the local morning. The float-rounding concern is a secondary issue (`sum.sh` rounds once at the end, which is fine for this purpose); it is not shown to be the cause.

## Observations (most important first)

1. `lib/window.sh:4-8`: the offset is read but unused.
   - `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` (line 4)
   - `start=$2` (line 6)
   - `end=$(( $2 + 86400 ))` (line 7)
   - The README (`README.md:3-4`) says a store's day runs from its *local* midnight to the next, and `stores.tsv` holds the offset from UTC. The code ignores this. For SYD the correct start is `day - 39600`, and `start` should be `$2 - offset` (end = start + 86400).

2. `logs/report.log:1212` confirms the wrong window for SYD:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   The start equals the UTC midnight for 2026-12-03 (1796256000), so the offset was not applied. The log line reports `tz_offset=39600`, but the current `bin/report.sh` / `lib/window.sh` never print a `tz_offset` field, so this log line was probably produced by a different version of the code. Unverified.

3. Reproduced the current code: `sh bin/report.sh SYD 1796256000` prints
   `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`.
   Expected window with the fix: start=1796216400, end=1796302800.

4. `data/stores.tsv:1-3`:
   ```
   SYD	39600
   LON	0
   NYC	-18000
   ```
   Offsets are in seconds, sign convention: local = UTC + offset (SYD is +11h). Confirm that convention; the README only says "offset from UTC".

5. `bin/report.sh:9-12`: the window is computed by `day_window` and passed to an awk filter `$2 == s && $1 >= a && $1 < b`. The filter itself is correct for half-open `[start, end)`; the bug is only in the window.

6. `lib/sum.sh:2-4`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` The sum uses awk floats, so there is possible float drift, and the log has `WARN sum float drift 0.000717 in partial (rounded at end)` (`logs/report.log:1205`, `:1209`). The drift is sub-cent per partial, so it is unlikely to explain a "far below" total. Not the main cause.

7. The log totals are inconsistent with the current code/data: `logs/report.log:1214` says `SYD rows=48 total=141236.17`, but the current run gives `2106.81`. Sales amounts in `data/sales.tsv` are ~25-52 per row, so 48 rows would be on the order of a couple thousand, not 141k. The log may come from a different dataset or an older build. Do not trust the log's totals for validation.

## Hypotheses
- **H1 (most likely):** the missing offset in `day_window` causes the wrong window for any non-zero-offset store (SYD, NYC). Fix: `start=$(( $2 - ${offset:-0} ))`, `end=$(( start + 86400 ))`, in `lib/window.sh`. Test: for SYD 1796256000, expect window `1796216400 1796302800`; for LON (offset 0) the output must be unchanged; for NYC (offset -18000) start should be `1796274000`.
- **H2 (secondary):** the sum is affected by float drift. Test: sum the SYD rows in the corrected window with integer cents (e.g. multiply by 100 and round) and compare with `sum_amounts` output. Expect at most a 1-cent difference.
- Also check whether the `day` argument is meant to be the UTC midnight of the *local date* (the README says so, so the fix should keep the argument as UTC midnight of the calendar date and subtract the offset).

## Open questions
- Sign convention of `stores.tsv` offsets (local = UTC + offset assumed, SYD +39600 is consistent with Sydney being ahead of UTC).
- Why the log's `tz_offset=39600` field and totals (141236.17) differ from the current code and data. Possibly an older build or dataset.
- What the store's own till shows for 2026-12-03 (the target value); not available in the repo.
- Whether `data/sales.tsv` timestamps are in UTC (assumed from the README: "unix-seconds").

## Where to look first
- `lib/window.sh` lines 4-8: the fix belongs here (apply the offset to start/end).
- `README.md` lines 3-5: the intended semantics (local midnight to next local midnight).
- `data/stores.tsv`: offsets used by the fix.
- `logs/report.log` lines 1212-1214 and 1654: evidence of the window bug and the inconsistent totals.
- `lib/sum.sh`: only if the corrected totals still differ from the till by cents.

## Not examined
- `data/sales.tsv` in full: only the first 5 lines were read. I did not verify the rows that fall in the missing 11-hour window for SYD (1796216400..1796256000). Counting them would confirm the size of the error.
- `bin/` other scripts and `.git` history: `git log` was blocked by the sandbox (approval required), so commit history was not checked.
- The rest of `logs/report.log` (139 KB): only grepped for SYD/window/warn lines.
- The `etl`/`sum` log entries beyond the lines above: not analysed.
