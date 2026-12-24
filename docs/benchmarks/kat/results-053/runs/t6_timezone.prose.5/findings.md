# Findings for the next agent

## Summary
The Sydney (and every non-UTC store's) day window is computed from the UTC midnight instead of the store's local midnight. `lib/window.sh` reads the store's UTC offset into `offset` and then never uses it, so SYD's 2026-12-03 total covers the wrong 24 hours. The cent-level float rounding in `lib/sum.sh` is real but far too small to explain "far below".

## Observations

1. **Offset is read but discarded** — `lib/window.sh:4-8`:
   - `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `: "${offset:=0}"`
   - `start=$2`
   - `end=$(( $2 + 86400 ))`
   
   The window is `[utc_midnight, utc_midnight + 86400)` for every store. `offset` is never referenced after line 5.

2. **README says the window should be local midnight** — `README.md:4`:
   - `A store's day runs from its local midnight to the next one; \`data/stores.tsv\` has each`
   - `data/stores.tsv` has the offsets: `data/stores.tsv:1` is `SYD	39600` (UTC+11), `:2` `LON	0`, `:3` `NYC	-18000` (UTC-5). Offsets are seconds east of UTC.

3. **The log confirms the window used for SYD is the UTC day** — `logs/report.log:1212`:
   - `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   - `1796256000` is exactly 20790 × 86400, i.e. UTC midnight. Local midnight for SYD (offset +39600) would be `1796256000 - 39600 = 1796216400`, so the correct window is `[1796216400, 1796302800)`.
   - `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`
   - `logs/report.log:1654`: `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000` — NYC (offset −18000) gets the same UTC window, so it is wrong too. (LON has offset 0, so it is correct by accident.)

4. **The current `bin/report.sh` does not print `tz_offset`** — `bin/report.sh:11`:
   - `echo "window store=$store start=$start end=$end" >&2`
   
   The log lines contain `tz_offset=...`, which the present script does not emit. The log was probably produced by a different version of the code, or the log line came from another path. Not yet settled (see Open questions).

5. **Rounding is only a sub-cent effect** — `lib/sum.sh:2-4`:
   - `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   - `awk '{ s += $1 } END { printf "%.2f\n", s }'`
   
   Log warnings (`logs/report.log:13`, `:28`, `:32`) show drift of 0.0003–0.0005, which is far below a cent. This does not explain Sydney being "far below". It is a minor hardening item, not the bug.

6. **Window bounds are passed unchanged into the awk filter** — `bin/report.sh:9-12`: `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`, then `awk ... $1 >= a && $1 < b`. Fixing `day_window` alone fixes the filter; no change is needed in `bin/report.sh` for the bounds.

## Hypotheses

- **H1 (main, strong):** `day_window` ignores the store offset. Fix: `start = $2 - offset` (offset is seconds east of UTC, so local midnight is UTC midnight minus offset), `end = start + 86400`. Remove the `: "${offset:=0}"` default or keep it only as a guard for unknown stores; note that an unknown store currently silently gets offset 0 and should probably error out.
  - Test: after the change, `sh bin/report.sh SYD 1796256000` should print `window store=SYD start=1796216400 end=1796302800`. Recompute SYD total for 2026-12-03 and compare with the till figure. The old total is 141236.17 (`logs/report.log:1214`).
  - Also check the sum for NYC, which will change too (start = 1796256000 + 18000 = 1796274000).
- **H2 (minor):** Summing floats in awk. Could switch to integer cents (`round($1*100)`) and divide at the end. Only worth doing if finance requires exact cents; it will not explain the reported gap.

## Open questions

- Why does the log contain `tz_offset=` when the current `bin/report.sh` does not print it? Check `git log -p` for `bin/report.sh` and `lib/window.sh` to see whether an earlier version used the offset and it was removed, or whether the log came from another script.
- Which day convention does the "till" use: the store's local calendar day (assumed here, as in README.md:4), or something else? Confirm against a till figure before changing the numbers.
- Does `1796256000` mean the day `2026-12-03` as the UTC midnight? I computed it as 20790 days × 86400 = UTC midnight, but I did not check the calendar date against the date library; the next agent should confirm the date mapping (2026-12-03 UTC midnight) before trusting the expected window.
- The `sales.tsv` timestamps I sampled (e.g. `1796084774`) fall outside the 2026-12-03 window in both interpretations; I did not verify the SYD sums by hand.

## Where to look first

1. `lib/window.sh` — the `offset` is computed and dropped. This is where the fix belongs.
2. `README.md:4-5` — the stated contract (local midnight, offsets in seconds).
3. `data/stores.tsv` — offset sign convention (east positive).
4. `logs/report.log:1212-1214` — the wrong SYD window and total to compare against.
5. `bin/report.sh:7-12` — how the window is consumed; no change expected here.
6. `lib/sum.sh` — rounding only; secondary.

## Not examined

- `git log` / `git show` history for `lib/window.sh` and `bin/report.sh`: not run, to save effort. This would answer the `tz_offset` question in Open questions.
- The rest of `logs/report.log` (139 KB): I only searched for `window`, `SYD`, `total` and read the first 40 lines. There may be other stores' windows or errors I did not see.
- `data/sales.tsv` beyond the first 15 rows: not summed; no independent check of the till figure was possible (no till data in the repo).
- Test files or a Makefile: none present in the file listing.
- No repository files were modified.
