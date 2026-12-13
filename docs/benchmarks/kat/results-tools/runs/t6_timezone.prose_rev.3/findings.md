# Findings

**Summary:** The wrong totals are a timezone bug, not rounding. `day_window` reads each store's UTC offset and then ignores it, so every store's "day" is the UTC day. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4-8` computes the offset but never applies it:
   - `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
   
   The window is always `[utc_midnight, utc_midnight+86400)`. The local day should be `[utc_midnight - offset, utc_midnight - offset + 86400)`.
2. `data/stores.tsv:1`: `SYD	39600`. The offsets are seconds east of UTC (`LON 0`, `NYC -18000`). So local midnight = UTC midnight minus offset.
3. `bin/report.sh:9-12` passes the window straight to awk and just trusts it:
   - `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`
   - `awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts`
   
   There is no bug here beyond consuming the wrong window.
4. `README.md:4` states the intended behaviour: "A store's day runs from its local midnight to the next one".
5. I reproduced it. `sh bin/report.sh SYD 1796256000` prints `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`. 1796256000 is 2026-12-03 00:00 UTC.
   - The correct SYD window is start=1796216400, end=1796302800 (UTC minus 39600).
   - I ran `awk '$2=="SYD" && $1>=1796216400 && $1<1796302800 {s+=$3;n++} END{printf "%.2f %d\n",s,n}' data/sales.tsv` and got `2192.90 48`.
   - So the current output is wrong by 85.89 on this data. SYD is the most affected store, because 39600 s is 11 h out of 24. LON (offset 0) is unaffected. NYC is also wrong, shifted by 5 h.
6. `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`.
   - The log shows the UTC window with `tz_offset=39600` printed next to it, so the offset was known and not applied.
   - The same pattern appears for NYC at `logs/report.log:1654` (`tz_offset=-18000`, start still the UTC midnight).
7. `lib/sum.sh:2-4` has a finance TODO: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring. The `float drift 0.000xxx` WARN lines in the log are below 0.001, so they cannot explain a gap of tens of percent. The rounding is harmless at this scale.

## Hypotheses
- Cause (high confidence, reproduced): the window ignores the offset. A fix is `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))` in `lib/window.sh`. Test it by running `sh bin/report.sh SYD 1796256000`, which should print `SYD 2192.90`. Also check NYC (offset -18000) and LON (unchanged).
- Sign convention: `SYD 39600` is UTC+11, so subtracting the offset is right. This matches the 48-row result above, but check that NYC moves the window the correct way, to start=1796274000.

## Open questions
- `logs/report.log:1214` says `SYD rows=48 total=141236.17`. That is not consistent with `data/sales.tsv`, which is only 432 rows with amounts under 100 and a SYD day total around 2k. The log may come from a different or larger dataset, or the log is partly synthetic. It does have rows=48, matching the correct window's row count, which is odd. I did not resolve this.
- The wrong-window total used 48 rows too (not checked row by row). I did not diff the exact rows that fall in or out of each window.
- The sales data covers only about 1796083726 to 1796342192 (roughly 3 days). Whether other days or stores have edge cases (DST, offsets that change) is unknown. `stores.tsv` has one fixed offset per store, so DST is not modelled.

## Where to look first
1. `lib/window.sh`: the fix goes here (apply `offset`).
2. `bin/report.sh:9-12`: confirm the callers' contract. The `day` argument is UTC midnight and the stderr "window" echo is useful for verification.
3. `README.md:4`: the spec.

## Not examined
- `logs/report.log`, past line ~742 and the matches I grepped for. It is about 2400 lines, mostly etl/DEBUG noise with `float drift` warnings. I only grepped for the window, SYD and total lines.
- `lib/sum.sh` behaviour beyond reading it. It is a plain awk float sum with `%.2f`, and I judged it irrelevant to this bug.
- git history (single commit). I made no changes to any file except this one.
