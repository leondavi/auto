# Findings: Sydney daily total wrong (report.sh)

## Summary
The day window is computed in UTC for every store. `day_window` in `lib/window.sh` reads each store's UTC offset but never uses it, so Sydney (offset +39600 s) gets the UTC day instead of its local day. Rounding is not the cause: the float drift is about 0.0005 per partial, far too small to explain the gap. The fix belongs in `lib/window.sh`.

## Observations (most important first)

1. `lib/window.sh:4-7` reads the offset and then ignores it:
   - `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `start=$2`
   - `end=$(( $2 + 86400 ))`
   The `offset` variable is set and never referenced again. `: "${offset:=0}"` on line 5 only defaults it. The README (`README.md:3-5`) says a store's day runs from its local midnight, and `data/stores.tsv` holds the offsets, so the code does not match the spec.

2. `data/stores.tsv:1` gives `SYD	39600`, so Sydney's local day for 2026-12-03 is UTC 2026-12-02 13:00 to 2026-12-03 13:00 (epoch 1796216400 to 1796302800). The code uses the UTC day, epoch 1796256000 to 1796342400. The window is shifted 11 hours.

3. `logs/report.log:1212` confirms the wrong window for Sydney:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   The start equals UTC midnight 2026-12-03 (1796256000 / 86400 = 20790 exactly), and `tz_offset=39600` is logged but not applied. The same wrong start is logged for NYC at `logs/report.log:1654` (`start=1796256000 end=1796342400 tz_offset=-18000`), so every store except LON (offset 0, where the bug has no effect) is affected.

4. `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`. This is the reported total for Sydney.

5. `bin/report.sh:9-12` passes the window from `day_window` into the awk filter `$1 >= a && $1 < b`, so the shifted window directly drops sales. `bin/report.sh:11` echoes `window store=... start=... end=...` without `tz_offset`, but the log line at 1212 includes `tz_offset=`. The log was therefore written by a different version of the script than the one in the repo. This matters for the open question below.

6. Rounding (secondary): `lib/sum.sh:2` has `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` The log shows `WARN sum float drift ... (rounded at end)` with drifts of 0.000344 to 0.000823 (e.g. `logs/report.log:13`, `:28`, `:32`, `:44`). Those are sub-cent, so they cannot account for a "far below" gap.

7. Direct check (awk over `data/sales.tsv`, columns are `<epoch> <store> <amount>`): for SYD, the UTC window (1796256000 to 1796342400) gives 48 rows, total 2106.81. The local window (1796216400 to 1796302800) gives 48 rows, total 2192.90. Both windows have 48 rows, which is consistent with a shift of 11 hours in a dense dataset.

## Hypotheses
- **H1 (main):** Missing offset application in `lib/window.sh`. The fix is to compute `start = $2 - offset` and `end = start + 86400`. Sign check: local midnight = UTC midnight − offset (for SYD, 1796256000 − 39600 = 1796216400, which matches the window above). To test, rerun `sh bin/report.sh SYD 1796256000` and confirm the window line shows start=1796216400 end=1796302800, then check the total equals the local-window sum (2192.90 by the check above).
- **H2 (not proven):** The log's SYD total of 141236.17 does not match the current `data/sales.tsv` (the same UTC window in the file sums to 2106.81). Either the log came from a different data file or an older script version (see Observation 5). This does not change the diagnosis, but it means the log cannot be used to validate the fixed number.

## Open questions
- Why the log's total (141236.17) is about 67× the total the current `sales.tsv` yields for the same UTC window (2106.81). Possibly a different `SALES` file was used (`bin/report.sh:8` allows overriding it with the `SALES` env var), or the log is from an older run. Not settled.
- Whether `sales.tsv` timestamps are UTC epoch seconds. The README says `<unix-seconds>`, which I took to mean UTC.
- Whether any consumer relies on the `: "${offset:=0}"` default for stores missing from `stores.tsv`. Unknown; the default of 0 is the current behaviour and probably fine.
- The rounding TODO in `lib/sum.sh:2` (finance's concern) is unresolved. Summing in integer cents (or using `printf` with a decimal-aware sum) would remove the drift, but it is not the cause of this report.

## Where to look first
- `lib/window.sh:4-8`: the offset is read and dropped. This is the bug.
- `bin/report.sh:9-12`: consumes the window; no change needed here if `day_window` is fixed.
- `data/stores.tsv:1-3`: offsets (SYD 39600, LON 0, NYC -18000). Use these to verify.
- `logs/report.log:1212`, `:1214`, `:1654`: evidence of the wrong window and totals.
- `lib/sum.sh:2-4`: rounding TODO, secondary.

## Not examined
- `logs/report.log` in full (139 KB). I read the first 60 lines and grepped for `window`, `SYD`, `ERROR`, `FAIL`. I did not check every SYD total line or whether other stores' totals in the log also match an expected figure.
- `data/sales.tsv` beyond a sample and the SYD counts. I did not check for duplicate rows, a header line, or non-UTC timestamps.
- Git history (`git log`) for when the offset line was dropped; not needed for diagnosis.
- I did not modify any repository file. The only file I created is this `findings.md`.
