# Findings

- **Summary:** The cause is not rounding. `day_window` computes the store's offset and then ignores it, so every store gets a UTC-midnight day window. Non-UTC stores (SYD, NYC) are summed over the wrong 24 hours. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is read from stores.tsv.
2. `lib/window.sh:6-7` `  start=$2` and `  end=$(( $2 + 86400 ))`. The offset is never used. The window is always [UTC midnight, +86400), which is wrong for any store with a non-zero offset. LON has offset 0, so it is unaffected.
3. `data/stores.tsv:1` `SYD	39600` (UTC+11 in December). `data/stores.tsv:3` is `NYC	-18000`. README.md says "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds."
4. `bin/report.sh:9` `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`. The caller passes the UTC midnight and uses only start and end. `bin/report.sh:12` filters `$1 >= a && $1 < b`.
5. Reproduction (I ran it): `sh bin/report.sh SYD 1796256000` (2026-12-03 UTC midnight) prints `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`. Summing SYD rows with the window shifted by the offset, `[1796256000-39600, 1796256000+86400-39600)`, gives 48 rows and `2192.90` (checked with an awk one-liner on data/sales.tsv). That is a difference of about 86, far more than a rounding error.
6. `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and `lib/sum.sh:4` `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. The log has many `WARN  sum     float drift 0.000477 in partial (rounded at end)` lines (e.g. logs/report.log:13). Drift is below 0.001, so it cannot explain a large shortfall. It is a red herring.

## Hypotheses
- The local day start is `utc_midnight - offset`, and the end is that plus 86400. Fix: in `day_window`, set `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. Test: SYD 1796256000 should give 2192.90, LON should be unchanged, and NYC should shift by +18000.
- The sign is derived from the Sydney example: local midnight is 11h earlier in UTC. I did not check NYC by hand.

## Open questions
- Whether the stores.tsv offsets are fixed or should observe DST. The data has fixed seconds and README says the offsets are in seconds, so I assume fixed.
- A store missing from stores.tsv silently gets offset 0 (`: "${offset:=0}"`, lib/window.sh:5). Is that intended?
- Whether the sales amounts have more than 2 decimals, which would make float summing matter at the cent level. I didn't check, and it is likely minor.
- I did not check whether the log's reported SYD total matches 2106.81 (the log is 139 KB).

## Where to look first
- `lib/window.sh`: the fix goes here (the offset is unused).
- `bin/report.sh`: it needs no change. Check only that the window is passed through.

## Not examined
- `logs/report.log` beyond the WARN lines. It is large and the repro already explains the shortfall.
- `lib/sum.sh` rounding behaviour in depth. The drift is about 1e-3 at most, so it is not the cause. If finance still wants it, it is a separate matter.
- Git history (single commit).
