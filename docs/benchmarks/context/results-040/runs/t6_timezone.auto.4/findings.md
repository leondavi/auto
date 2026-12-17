# Findings

- **Summary:** The cause is the timezone, not rounding. `day_window` in `lib/window.sh` reads the store's UTC offset and then never uses it, so every store's "day" is the UTC day. That is wrong for SYD (+11h) and NYC (-5h). LON (offset 0) is unaffected. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` reads `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`, but `offset` is not used afterwards:
   - `lib/window.sh:6` `  start=$2`
   - `lib/window.sh:7` `  end=$(( $2 + 86400 ))`
2. `data/stores.tsv:1` `SYD	39600`, `data/stores.tsv:3` `NYC	-18000`. These are offsets in seconds east of UTC.
3. `bin/report.sh:12` filters sales with `$1 >= a && $1 < b`, using whatever window `day_window` returns.
4. I checked with awk on `data/sales.tsv`, SYD, day 2026-12-03 (UTC midnight 1796256000):
   - UTC window (what the report uses now): 932.01 + 1174.80 = **2106.81**
   - Local window `[1796256000-39600, +86400)`: 1018.10 + 1174.80 = **2192.90**
5. `logs/report.log` has many lines like `WARN  sum     float drift 0.000477 in partial (rounded at end)` (e.g. lines 13, 28, 32). Every drift is under 0.001, so this can't explain whole-dollar gaps. The `TODO(finance)` at `lib/sum.sh:2` is a red herring.

## Fix
- In `day_window`: `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`.
- Sign check: a store's local midnight in UTC is the UTC midnight minus the offset.
- DST is not modelled (the offsets are fixed). Leave that as is unless the person running this asks for it.

## Hypotheses
- The fix should give SYD 2192.90 for 2026-12-03. Test: `sh bin/report.sh SYD 1796256000`.

## Open questions
- Whether the till's figure equals 2192.90 exactly. I have no till data.

## Not examined
- I did not read `logs/report.log` beyond grepping for WARN lines.
- I did not check NYC numbers.
