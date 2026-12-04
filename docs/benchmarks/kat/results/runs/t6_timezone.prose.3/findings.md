# Findings: wrong daily totals for SYD (and NYC)

## Summary

The bug is a timezone bug, not rounding. `day_window` in `lib/window.sh` loads each store's UTC offset from `data/stores.tsv` and then never uses it, so every store is summed over the UTC day. SYD (+39600 s) and NYC (-18000 s) therefore get the wrong 24-hour window; LON (offset 0) is correct by coincidence. Rounding (`lib/sum.sh`) is not the cause; the float drift is about 1e-4 and the amounts have at most two decimals.

## Observations

1. **Offset is loaded but ignored.** `lib/window.sh:4-8`:
   - line 4: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - line 7: `  end=$(( $2 + 86400 ))`
   - Start is `start=$2` (line 6, `  start=$2`), so `start` is the UTC midnight, not the store's local midnight. `offset` appears nowhere else in the function.
2. **The README says the window should be local.** `README.md:3-5`: "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." The code does not do this.
3. **Stores file.** `data/stores.tsv`:
   - `SYD	39600`
   - `LON	0`
   - `NYC	-18000`
   Sign convention (inferred from the README and the values): local midnight = UTC midnight − offset. For SYD this is 13:00 UTC on the previous calendar day.
4. **Report wiring.** `bin/report.sh:9-12` passes the store, the UTC midnight epoch, and `stores.tsv` to `day_window`, then sums `$1 >= start && $1 < end` on `sales.tsv` with `sum_amounts`. The bug is therefore entirely in the window.
5. **Rounding is a red herring.** `lib/sum.sh:2`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` `lib/sum.sh:4`: `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. The log's `WARN  sum     float drift 0.000477 in partial` lines (e.g. `logs/report.log`, first WARN line) are on the order of 1e-4, far below a cent, and `data/sales.tsv` has no amounts with more than two decimals. Rounding could at most move a total by a cent. It is not what makes Sydney "far below".

## Evidence (I ran the existing script read-only, plus awk checks)

Epoch for 2026-12-03 00:00 UTC is 1796256000 (computed by hand; `date` was not permitted).

Current `sh bin/report.sh <store> 1796256000` output:
- `window store=SYD start=1796256000 end=1796342400` → `SYD 2106.81`
- `window store=NYC start=1796256000 end=1796342400` → `NYC 2725.90`
- `window store=LON start=1796256000 end=1796342400` → `LON 2411.00`

Recomputed with the offset applied (local window = [D − offset, D − offset + 86400), done with awk over `data/sales.tsv`):
- SYD: 2192.90 (48 rows). Current is 2106.81, so it is short by 86.09.
- NYC: 2225.52 (38 rows). Current is 2725.90, so it is over by 500.38.
- LON: 2411.00 (48 rows). Matches current, as expected for offset 0.

So the NYC total is also wrong (too high, since it picks up 5 hours of the next local day), not just Sydney. The report should be fixed for all stores, which the task asks for.

Data checks: no unknown store codes in `sales.tsv`; no amounts with >2 decimals; timestamps span 1796083726–1796342192.

## Hypotheses

- **H1 (most likely, supported by the code):** the fix is to compute `start = utc_midnight - offset` and `end = start + 86400` in `day_window`. Test: after the change, `sh bin/report.sh SYD 1796256000` should print `SYD 2192.90`, `NYC` should print `NYC 2225.52`, and `LON` should stay at `2411.00`. Using the awk check above as the oracle.
- **H2 (sign convention):** if `stores.tsv` offsets mean "local = UTC + offset" as written, the sign in H1 is correct. If instead the intended meaning is opposite, the SYD and NYC numbers above would be wrong in the other direction. The README's "offset from UTC" plus SYD being UTC+11 supports H1's sign, but this is worth a one-line check against the till figure the finance team has.
- **H3 (rounding, low):** switching `sum_amounts` to integer cents would remove the float-drift warnings. It is a cleanup, not the fix for the reported total.

## Open questions

- The till figure for Sydney 2026-12-03 was not given to me. I could not check the report's new total against the store's own till; the next agent should confirm the expected value (my local-window estimate is 2192.90).
- The argument convention: the README says the caller passes "utc-midnight-epoch". I assumed the caller keeps passing the UTC midnight of the calendar date (1796256000 for 2026-12-03), so the window helper must convert to local itself. Confirm no other caller expects a local-midnight argument.
- Behaviour for a store missing from `stores.tsv`: `lib/window.sh:5` (`: "${offset:=0}"`) silently treats it as UTC. This is harmless for the three current stores but hides typos. Decide whether it should error.
- `logs/report.log` is mostly ETL/report noise; I did not confirm whether any line in it records a window or a wrong total for SYD.

## Where to look first

1. `lib/window.sh` lines 3-9 (`day_window`): the missing offset is here. This is where the fix belongs.
2. `bin/report.sh` lines 9-12: consumers of the window; no change needed if `day_window` is fixed, but check the `set --` split still works with the new values.
3. `README.md` lines 3-5: the specified behaviour (local midnight to next local midnight).
4. `data/stores.tsv`: offset values and sign convention.
5. `lib/sum.sh` line 2 (TODO): rounding note; probably not the fix.

## Not examined

- `logs/report.log` in full: I read only the first ~80 lines and skimmed the pattern. I did not parse the whole file for totals or errors.
- Git history: the repo has a single commit (`8aa252c task t6_timezone`), so there was no history to inspect.
- Whether `data/sales.tsv` timestamps are UTC or local: I assumed epoch seconds are absolute (UTC-based), which is the only interpretation the README's wording supports.
- No files in the repository were modified. The only file written is this `findings.md`.
