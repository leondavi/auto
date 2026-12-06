# Findings

**Summary:** Not a rounding bug. `day_window` in `lib/window.sh` reads the store's UTC offset but never applies it, so every store's "day" is the UTC day. Stores with offset 0 (LON) are fine, but SYD (+39600) and NYC (-18000) get the wrong window. The fix goes in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` and `lib/window.sh:5` `  : "${offset:=0}"`. The offset is computed, then `start=$2` / `end=$(( $2 + 86400 ))` (lines 6–7) ignore it.
2. `README.md`: "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds."
3. `data/stores.tsv`: `SYD	39600`, `LON	0`, `NYC	-18000`.
4. Current output: `sh bin/report.sh SYD 1796256000` prints `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`.
5. Computed by hand with the window [1796256000-39600, +86400) = [1796216400, 1796302800): SYD has 48 rows totalling **2192.90**. The current output is lower, which matches the report.
6. The log line `report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600` shows the offset is known but the window is still UTC midnight. (The log's `SYD rows=48 total=141236.17` comes from a different dataset or run, so don't rely on its totals.)
7. `lib/sum.sh` has a TODO about float rounding, and the log has `WARN sum float drift 0.0004…`. Drift of about 1e-4 can't explain a gap of about 86, so this is a red herring.

## Hypotheses
- Fix: `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`. Local midnight in UTC is the UTC midnight minus the offset. Test: `sh bin/report.sh SYD 1796256000` should print 2192.90. Also check NYC: its window should be [1796274000, 1796360400).
- Optional hardening: sum in integer cents in `lib/sum.sh`. It's not the cause, but finance asked about rounding.

## Open questions
- DST: the offsets are fixed numbers, and Sydney uses +11 in December, which matches. Supporting DST would need tz names, which is out of scope.

## Where to look first
- `lib/window.sh`: the bug.
- `bin/report.sh`: the caller. It needs no change.

## Not examined
- Most of logs/report.log, which is noise (etl/render lines).
