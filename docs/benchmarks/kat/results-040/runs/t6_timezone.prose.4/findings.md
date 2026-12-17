# Findings

## Summary
The Sydney total is wrong because the day window ignores the store's UTC offset. `day_window` computes the offset and then never uses it, so every store's day is taken as UTC midnight to UTC midnight. Rounding is not the cause of the gap; it only affects the last cent or so. The fix belongs in `lib/window.sh`.

## Observations (most important first)

1. `lib/window.sh:4-8` — the offset is read but never applied:
   - `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `  : "${offset:=0}"`
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
   
   The README says a store's day runs from its local midnight to the next one (`README.md:4`), and `data/stores.tsv:1` gives `SYD	39600`. For Sydney, local midnight for 2026-12-03 is UTC 2026-12-02 14:00, i.e. `1796256000 - 39600 = 1796216400`. The code instead uses `1796256000`.

2. `logs/report.log:1212` — the run confirms the window used:
   - `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   
   `start=1796256000` is the UTC midnight, so the offset was not applied. The line also reports `tz_offset=39600`, but the current `bin/report.sh:11` prints only `window store=... start=... end=...` with no offset field, so this log line was probably produced by a different version of the script. Not resolved.

3. `logs/report.log:1214` — `1796258697 INFO  report  SYD rows=48 total=141236.17`. This is the wrong total (48 rows in the 11-hour-shifted window).

4. `data/stores.tsv:1-3` — offsets are `SYD 39600`, `LON 0`, `NYC -18000`. Only LON (offset 0) is unaffected by the bug, which matches "some stores".

5. `lib/sum.sh:2-4` — rounding:
   - `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   - `  awk '{ s += $1 } END { printf "%.2f\n", s }'`
   
   The log drift warnings (e.g. `logs/report.log:13` `float drift 0.000477`) are around 0.0005 per partial, so rounding explains at most a cent or so per store-day. It does not explain a "far below" total. Still worth noting, since the TODO is explicit.

6. `bin/report.sh:9-12` — the window is computed via `day_window` and then passed to the awk filter `$1 >= a && $1 < b`. The filter and sum are correct for the timestamp column: `data/sales.tsv` is `<unix-seconds>	<store>	<amount>` (e.g. `data/sales.tsv:1` `1796084774	SYD	52.38`), so `$1`=epoch, `$2`=store, `$3`=amount is right.

## Hypotheses

- **Main (likely, high confidence):** `day_window` should set `start = $2 - offset` and `end = start + 86400` (equivalently `end = $2 - offset + 86400`). Sign check: SYD offset +39600 means local is ahead of UTC, so local midnight is earlier in UTC, hence subtract. Test: after the change, `sh bin/report.sh SYD 1796256000` should print `window store=SYD start=1796216400 end=1796302800`. LON should be unchanged (`offset=0`). NYC should give `start = 1796256000 + 18000 = 1796274000`.
- **Secondary (lower confidence):** the sum uses floats. Summing integer cents (or `awk` with `sprintf` per row and integer addition) would remove drift. Test: compare totals for a store-day before and after changing `sum.sh` to integer cents.
- **Unknown:** whether the `tz_offset=` log line means there is a second copy of the code or a differently-versioned script elsewhere. Test: check `git log -p` for `window.sh` / `report.sh`, and check whether any other script prints `tz_offset`.

## Open questions
- Whether the expected store-day for SYD should be checked against the till data. I did not have the till figures, so I cannot confirm the exact expected total.
- Whether the 1212 log line came from the current code. I did not run the script.
- Whether `: "${offset:=0}"` (line 5) was meant as a default for a missing store. Currently a store missing from `stores.tsv` silently gets UTC; that may be intended or may hide an error.

## Where to look first
- `lib/window.sh` — the fix belongs here: apply `offset` to `start` (and `end` follows). This is where the bug is.
- `bin/report.sh` — only calls `day_window`; no change expected here, though its stderr line may need an offset field if logging is wanted.
- `data/stores.tsv` — source of offsets; correct as given.
- `logs/report.log:1212-1214` — the evidence trail.

## Not examined
- `git log` / history of `lib/window.sh` and `bin/report.sh` — not checked, to keep the investigation short. Could show whether the offset line was removed in a recent commit.
- `data/sales.tsv` beyond the first few rows and the SYD sample — I did not compute the expected Sydney total for 2026-12-03 from raw rows.
- `README.md` beyond the first lines — no other content present.
- Repository was not modified.
