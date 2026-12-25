# Findings: Sydney 2026-12-03 total wrong

## Summary
The bug is not rounding. `lib/window.sh` computes each store's UTC offset and then never applies it, so every store's day window is the UTC day instead of the store's local day. For SYD (offset +39600 s) the window is shifted 11 hours too late, so the day's sales are wrong. The fix belongs in `lib/window.sh`. The log total for SYD does not match the data file, which is unexplained (see Open questions).

## Observations (most important first)

1. **The offset is read and then discarded.** `lib/window.sh:4-8`:
   - line 4: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - line 5: `  : "${offset:=0}"`
   - line 6: `  start=$2`
   - line 7: `  end=$(( $2 + 86400 ))`
   - `offset` is never used in the window arithmetic. The window is `[utc_midnight, utc_midnight+86400)` for every store.

2. **The README says the window should be local.** `README.md:4`: "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds."

3. **Store offsets.** `data/stores.tsv:1`: `SYD	39600` (UTC+11). `:2` `LON	0`. `:3` `NYC	-18000`.

4. **Caller passes UTC midnight.** `bin/report.sh:2` says the day arg is "its UTC midnight". `bin/report.sh:9` calls `day_window "$store" "$day" "$here/data/stores.tsv"`. The correct window for SYD on 2026-12-03 is local midnight, which is `1796256000 - 39600 = 1796216400`, through `1796302800`. The current code uses `1796256000`–`1796342400`.

5. **Effect on SYD.** Using the awk filter from `bin/report.sh:12` directly against `data/sales.tsv`:
   - Current (uncorrected) window `1796256000`–`1796342400`: 48 rows, total 2106.81.
   - Corrected window `1796216400`–`1796302800`: 48 rows, total 2192.90.
   - The difference is 86.09 across the rows that fall in the 11-hour shift. The row count is the same, so this is a shifted-boundary problem, not a missing-row problem.
   - `1796256000` converts to `2026-12-03 00:00:00 UTC`, so the bug is consistent with the reported date.

6. **Log window line uses the uncorrected start.** `logs/report.log:1212`: `window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The `tz_offset=39600` is logged, but the start is still the UTC midnight, which confirms the offset is not applied.

7. **Log total for SYD does not match the data.** `logs/report.log:1214`: `SYD rows=48 total=141236.17`. The data file gives 2106.81 for the same window with 48 rows. The log total is about 67 times larger with the same row count. This does not fit a rounding issue.

8. **Rounding is a red herring.** `lib/sum.sh:2`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` `lib/sum.sh:4`: `awk '{ s += $1 } END { printf "%.2f\n", s }'`. Float drift is a few thousandths (`logs/report.log:13` `float drift 0.000477`, and many similar WARN lines), which cannot explain a multi-hundred-dollar gap. Summing in awk and rounding once at the end is fine at this scale.

9. **Stderr format differs from the current code.** `bin/report.sh:11` prints `window store=$store start=$start end=$end` with no `tz_offset`. The log's window line includes `tz_offset=39600`, so the log was probably produced by a different version of the script.

## Hypotheses

- **H1 (most likely, primary cause):** `lib/window.sh` ignores `offset`. Test: after fixing, `sh bin/report.sh SYD 1796256000` should print a window start of `1796216400` (stderr) and a total of `2192.90` against the current data. Also check that LON (offset 0) is unchanged and NYC (offset -18000) shifts forward by 5 hours.
- **H2 (for the log discrepancy):** the log came from a different data set or a different script version. Test: check whether `data/sales.tsv` at the time of the log run had different amounts, or whether the log's per-store totals match the data when summed under a different window.

## Open questions

- Why does `logs/report.log:1214` report `total=141236.17` when the data for the same window sums to about 2107? The per-row amounts in `data/sales.tsv` are about 6 to 80. I did not find a cause. It may be from a different data snapshot. The "far below the till" wording in the report does not match the log, which shows a total far above the data.
- What does the store's till report for SYD 2026-12-03? I do not have the till figure, so I cannot confirm that 2192.90 is the right answer.
- Does `sum_amounts` ever receive empty input (a store with no rows)? `printf "%.2f"` on an empty awk sum prints `0.00`, so that is probably fine, but I did not test it.
- The fix might need to change the arguments to `day_window`, since `bin/report.sh:2` documents the day as UTC midnight. The next agent should decide whether to keep that contract and add the offset inside `day_window`, or change the caller.

## Where to look first

1. `lib/window.sh:4-8`: the unused `offset` and the UTC-only `start`/`end`. This is the bug.
2. `bin/report.sh:2, 7-12`: the caller's contract (UTC midnight in, window out) and the filter on `$1 >= a && $1 < b`.
3. `README.md:4`: the spec for local-day windows.
4. `data/stores.tsv:1`: SYD offset `39600`.
5. `logs/report.log:1212-1214`: the window and total lines for SYD.

## Not examined

- **git history:** the repo has one commit (`97e27f9 task t6_timezone`), so there is no history to compare against. I did not check `git show` for the diff of `lib/window.sh`.
- **Rest of the log:** I searched for SYD, WARN, and window lines, and read only the first 30 lines and lines 1205-1216. I did not read the other ~2,400 lines, which contain per-store totals for NYC and LON that I could use to check the log against the data.
- **Other stores and days:** I checked only SYD 2026-12-03. I did not run NYC or LON through the corrected window.
- **`lib/sum.sh` float behavior:** I did not test whether summing in awk changes any cent amount versus summing in integer cents. The drift is small, so I judged it not to be the cause.
- **I did not run `bin/report.sh`.** The shell calls available to me were limited, so my numbers come from awk over the raw data using the same filter as `bin/report.sh:12`. I did not modify any repository file.
