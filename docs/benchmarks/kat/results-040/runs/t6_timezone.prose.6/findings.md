# Findings: Sydney daily sales wrong for 2026-12-03

## Summary
The window computation ignores each store's UTC offset. `day_window` reads the offset from `data/stores.tsv` into a variable and then never uses it, so every store's "day" is the UTC day, not the store's local day. For SYD (offset +39600 s = UTC+11) this shifts the window 11 hours late and drops the first 11 hours of the local day. Fix belongs in `lib/window.sh`. Rounding is not the cause (see Hypotheses).

## Observations

1. **`lib/window.sh:4`**: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is looked up here...
2. **`lib/window.sh:6-7`**: `  start=$2` / `  end=$(( $2 + 86400 ))`. ...but the window is built from the raw UTC midnight. `offset` is never referenced again in the file. This is the bug.
3. **`data/stores.tsv`**: `SYD	39600` (UTC+11), `LON	0`, `NYC	-18000`.
4. **`README.md:4-5`**: "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." The code does not implement this.
5. **`bin/report.sh:9-10`**: `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")` / `start=$1 end=$2`. The caller passes the UTC midnight (`report.sh` header: "the day given as its UTC midnight") straight through, so the bug reaches the sum.
6. **`logs/report.log:1212`**: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The start equals the UTC midnight for 2026-12-03 (1796256000). With the offset applied, the Sydney start should be 1796256000 − 39600 = **1796216400** (local midnight, 2026-12-02 13:00 UTC), end 1796302800.
7. **`logs/report.log:1214`**: `1796258697 INFO  report  SYD rows=48 total=141236.17`. This total does not match the data file (see Open questions).
8. **Window math check** (awk over `data/sales.tsv`, `$2` = store, `$3` = amount):
   - current (UTC-midnight) window `[1796256000, 1796342400)`: SYD 48 rows, sum 2106.81
   - correct local-day window `[1796216400, 1796302800)`: SYD 48 rows, sum 2192.90
   - So the current code omits 86.09 of Sydney sales for that day and includes 11 hours of the next local day.
9. **`lib/sum.sh:2`**: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` Relevant to the "rounding" suspicion, but see Hypotheses.
10. **`logs/report.log`** has many `WARN  sum     float drift 0.000xxx in partial (rounded at end)` lines (e.g. line 13, 28, 32, 1209, 1217). The drift values are ~1e-4 to 1e-3, i.e. sub-cent.

## Hypotheses

- **H1 (primary, strongly supported):** `day_window` ignores the store's offset. Fix: compute `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))` in `lib/window.sh`, keeping `offset` numeric (`: "${offset:=0}"` already exists at line 5, so the default case is handled). Check the sign against NYC: offset −18000 gives start = day + 18000, i.e. 05:00 UTC, which is local midnight in New York. Correct.
  - Test: after the fix, `sh bin/report.sh SYD 1796256000` should log `window store=SYD start=1796216400 end=1796302800`, and the total should match an independent awk sum over that window (2192.90 by my calculation on the current file, 48 rows). LON (offset 0) output must be unchanged. NYC should use start 1796274000.
- **H2 (rounding): unlikely to be the cause.** Float drift in `sum_amounts` is sub-cent per partial (log WARN lines show 0.00016–0.00087), and `%.2f` is applied once at the end. That can change a total by at most a cent or so; it cannot explain a "far below" gap. Worth keeping the `sum.sh` TODO in mind, but it is not the reported bug. If finance wants exact cents, summing integer cents would be the robust approach, but that is a separate change.
- **H3:** the `set -- $(...)` word-splitting in `bin/report.sh:9` is fine for these numeric values; not a cause.

## Open questions

- **Log total vs file total:** `logs/report.log:1214` reports SYD `total=141236.17` for 48 rows, but the sum of those 48 rows from `data/sales.tsv` over the logged window is 2106.81. The log's `partial=` / `total=` numbers look inconsistent with the amounts in the data (the amounts are ~0–100 each). I could not determine what produced the logged total. It may be an unrelated bug in how the log values are computed, or the log may come from a different data source. The next agent should confirm which number finance compares against. The fix should be verified against the data file, not the log.
- **Till figure:** I do not have the store's own till total for Sydney 2026-12-03, so I cannot confirm the "far below" magnitude or the exact expected value.
- **Is "2026-12-03" the local day or UTC day** as the user means it? I assumed the local Sydney day 2026-12-03 = UTC epoch 1796256000 as the `day` argument, consistent with the log's `start=1796256000`.

## Where to look first

1. **`lib/window.sh`** (lines 4–8): the bug. Apply the offset to `start`.
2. **`bin/report.sh`** (lines 7–13): callers; no change expected, but confirm it still passes `day` as UTC midnight and the window is used for both awk bounds (`$1 >= a && $1 < b`, line 12).
3. **`README.md`**: already describes the intended local-day behaviour; no change needed.
4. **`logs/report.log`** lines 1212–1214: the Sydney run's window and total for comparison.

## Not examined

- `.git` history and the other commits: not checked; the commit `d53d0a2 task t6_timezone` is the only recent one in the status snapshot.
- The full `logs/report.log` (139 KB): only searched for `window`, `SYD`, `2026-12`, and read around the relevant lines. Other stores' totals in the log were not compared to the data.
- `data/sales.tsv` beyond the spot checks: I used awk range sums for SYD only; I did not verify LON or NYC numbers, or check for duplicate or malformed rows.
- `bin/report.sh` run itself: I did not execute it (the environment restricts commands, and I did not need to, since the awk calculation was direct).
