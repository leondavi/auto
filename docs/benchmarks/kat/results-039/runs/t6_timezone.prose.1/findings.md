# Findings: Sydney daily total wrong (2026-12-03)

**Summary:** The main bug is in `lib/window.sh`: `day_window` reads each store's UTC offset and then never uses it, so every store's day is taken as the UTC day instead of its local day. Sydney (offset +39600) is off by about 11 hours, so its window misses the sales that fall in its local evening. Rounding is not the cause. The fix belongs in `lib/window.sh`.

## Observations

1. **Offset is computed but ignored** — `lib/window.sh:4-7`:
   - `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `: "${offset:=0}"`
   - `start=$2`
   - `end=$(( $2 + 86400 ))`

   `start` is the UTC midnight passed in, not the store's local midnight. The `offset` variable is never read after line 4-5.

2. **Documented contract is violated** — `README.md:3-5`: "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." The code implements UTC midnight for all stores.

3. **Offsets** — `data/stores.tsv:1-3`:
   - `SYD	39600`
   - `LON	0`
   - `NYC	-18000`

   Sydney is UTC+11, so its local midnight for a given date is 39600 s *before* that date's UTC midnight. Expected window for 2026-12-03 SYD: start = 1796256000 − 39600 = **1796216400**, end = **1796302800**. Current code uses start = 1796256000, end = 1796342400. (Derivation: 2026-12-03 00:00 UTC = 1796256000; I computed this from the 2026-01-01 epoch 1767225600 plus 336 days.)

   Sign check for NYC (offset −18000): correct start = $2 − offset = $2 + 18000, which is local midnight at 05:00 UTC. So the fix is `start = $2 - offset`, `end = start + 86400`. The LON case (offset 0) is unaffected, which is why only some stores are wrong.

4. **Effect on Sydney's total, computed from `data/sales.tsv` with awk:**
   - Correct local window [1796216400, 1796302800): rows=48, total=**2192.90**
   - Current UTC window [1796256000, 1796342400): rows=48, total=**2106.81**
   - Difference: 86.09. Both windows contain 48 rows, so the bug moves rows in and out of the window rather than dropping a fixed set. The exact set of rows that differ was not listed.

5. **Log total does not match the data** — `logs/report.log:1212` and `:1214`:
   - `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   - `1796258697 INFO  report  SYD rows=48 total=141236.17`

   The window in the log is the same wrong UTC window the code produces, so the log is consistent with the bug. But the total `141236.17` for 48 rows cannot come from `data/sales.tsv`, where each amount is under ~100 and the sum for this window is ~2107. The log's total is also far above the till figure implied by the report. This log line may come from a different version of the script or different data. See Open questions.

6. **The log line format does not match the current script** — `bin/report.sh:11` prints `window store=$store start=$start end=$end` with no `tz_offset=` field. The log's `tz_offset=39600` suggests a different revision of the script produced the run. Git history could not be checked (see Not examined).

7. **Rounding is a red herring, and is only a minor issue** — `lib/sum.sh:2-4`:
   - `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   - `awk '{ s += $1 } END { printf "%.2f\n", s }'`

   The log shows `WARN sum float drift 0.000xxx in partial (rounded at end)` at e.g. `logs/report.log:13`, `:28`, `:32`, all under 0.001 per partial. These drifts are far too small to explain a window error of ~86. Summing in integer cents would be a sound hardening, but it is not the fix for this report. All 432 rows in `data/sales.tsv` are well-formed (`^\d+\tSTORE\t\d+\.\d{2}$`), so there is no parsing problem.

8. **Script wiring** — `bin/report.sh:9` calls `day_window "$store" "$day" "$here/data/stores.tsv"` and then uses `$1`/`$2` as start/end (line 10). The argument order matches `lib/window.sh:2`. The report passes the UTC-midnight epoch as `$day`, which matches the README and `bin/report.sh:2`.

## Hypotheses

- **H1 (primary, high confidence):** `day_window` ignores the offset, so non-UTC stores get the UTC day. Test: change `lib/window.sh` to `start=$(( $2 - offset ))`, then run `sh bin/report.sh SYD 1796256000` and check that the stderr line shows `start=1796216400 end=1796302800` and the total is 2192.90 (the awk check above). Also run LON (should be unchanged) and NYC.
- **H2 (secondary, low impact):** Float summation adds sub-cent drift. Test: compare the awk `%.2f` total against an integer-cents sum for each store and day. Expect differences of at most 0.01.

## Open questions

- Where does the log's `total=141236.17` come from? It is not reproducible from `data/sales.tsv`. Possibilities: a different data file (the `SALES` env var in `bin/report.sh:8` allows this), an older script revision, or a different store/day. Running `sh bin/report.sh SYD 1796256000` directly and comparing would settle it.
- What is the "till" figure for Sydney? It was not in the repo. Without it, the expected total (2192.90 under H1) is inferred from the README contract, not confirmed against the till.
- Whether the report should also cover the NYC and LON totals for the same day; those were not computed.

## Where to look first

1. `lib/window.sh:4-7` — the offset is read and then dropped. This is the bug.
2. `README.md:3-5` — the intended semantics (local midnight).
3. `data/stores.tsv` — offset sign convention (seconds east of UTC).
4. `bin/report.sh:9-13` — caller; no change expected, but it prints the window to stderr, which is useful for verification.
5. `lib/sum.sh` — rounding TODO; optional hardening only.

## Not examined

- **Git history:** `git log -p -- lib/window.sh bin/report.sh` was refused as needing approval, so I could not see when the offset was dropped or whether an earlier version used it. The repo has one commit visible in `.git/logs/HEAD`.
- **Full `logs/report.log`:** only the first 60 lines and the lines matching the window/total/ERROR patterns were read. The log is 139 KB and mostly `etl` and `sum` debug noise. I did not scan every `report` line for other stores or days.
- **`data/sales.tsv` beyond the SYD window:** I did not check whether other stores' values differ from expectations. Sales range is 1796083726 to 1796342192 (432 rows).
- **No code was executed:** the repo was not modified and `bin/report.sh` was not run, since the task was investigation only and the run commands were not approved.
