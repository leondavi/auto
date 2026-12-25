# Findings: Sydney daily total wrong (investigation only, no repo files changed)

## Summary
The root cause is that `day_window` in `lib/window.sh` reads each store's UTC offset from `data/stores.tsv` but never applies it, so every store's day is computed as the UTC day. For SYD (+39600 s) the window is 11 hours late relative to the local day. Rounding in `sum_amounts` is not the cause; the float-drift WARN lines are noise at this magnitude.

## Observations (most important first)

1. **The offset is read but discarded.** `lib/window.sh:4`:
   `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   `lib/window.sh:5`:
   `  : "${offset:=0}"`
   `lib/window.sh:6`:
   `  start=$2`
   `lib/window.sh:7`:
   `  end=$(( $2 + 86400 ))`
   `offset` is never used. `start` equals the UTC midnight passed in, and `end` is that plus 86400. The fix belongs here: `start` should be `$2 - offset` (local midnight), and `end` should be `start + 86400`.

2. **The store offset data.** `data/stores.tsv` line 1: `SYD	39600`, line 2: `LON	0`, line 3: `NYC	-18000`. SYD is +11 h (AEDT, correct for December). A store with no row silently gets offset 0 (`lib/window.sh:5`), which hides typos in store codes.

3. **The caller documents the UTC-midnight convention.** `bin/report.sh:2`: `# Total sales for one store and one day (the day given as its UTC midnight).` `bin/report.sh:9`: `  set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`. The README (`README.md:4`) says a store's day runs from its *local* midnight to the next. Code and README disagree on the boundary; the README is the stated intent.

4. **The log shows the same bug.** `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   Start 1796256000 is 2026-12-03T00:00:00Z, i.e. the UTC midnight, even though `tz_offset=39600` was logged. The log line format (`tz_offset=`) does not match the current `bin/report.sh:11` (`window store=... start=... end=...`), so the log was produced by a different version of the script. Treat the log as evidence of the symptom, not of current code.

5. **Log total for SYD.** `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`. Rows=48 matches what the current window selects in `data/sales.tsv`, but the magnitude does not (see Open questions).

6. **Rounding is not the problem.** `lib/sum.sh:2` has the TODO `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and `lib/sum.sh:4`: `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. For the local-window SYD rows, an integer-cents sum equals the float sum to 2 dp (219290 cents = 2192.90), so rounding changes nothing here. `logs/report.log` contains many `WARN  sum     float drift 0.0004...` lines (e.g. line 13: `1796256323 WARN  sum     float drift 0.000477 in partial (rounded at end)`). Double-precision drift on sums of ~50-value cents amounts should be ~1e-12, far below 0.0005, so these warnings look spurious; they should not be taken as the cause of a large error.

7. **Sales data is clean.** Every amount in `data/sales.tsv` has exactly 2 dp, and all store codes are SYD/LON/NYC (checked with awk; no odd lines). The file has 432 lines (`wc -l`). Format is `<unix-seconds> <store> <amount>`.

## Computed numbers (for verifying the fix)

Epoch math: 2026-12-03T00:00:00Z = 1796256000 (`2026-01-01 = 1767225600`, +336 days × 86400).
SYD local day 2026-12-03 = [1796216400, 1796302800) (UTC midnight − 39600, and +86400).

Run against `data/sales.tsv`:
- Current code window [1796256000, 1796342400): SYD n=48, sum **2106.81**.
- Correct local-day window [1796216400, 1796302800): SYD n=48, sum **2192.90** (integer-cents check: 219290).

So the fix should change SYD for 2026-12-03 from 2106.81 to 2192.90 on the local data. The rows shift in both directions: some SYD rows from the 11 hours before UTC midnight are now included, and some from the 11 hours after are dropped.

## Hypotheses

- **H1 (primary, strongly supported):** `day_window` ignores `offset`. Test: after changing `lib/window.sh:6-7` to `start=$(( $2 - offset ))` / `end=$(( start + 86400 ))`, run `sh bin/report.sh SYD 1796256000` and expect `SYD 2192.90` plus stderr `window store=SYD start=1796216400 end=1796302800`. LON (offset 0) must be unchanged; NYC should move to start=1796274000.
- **H2 (secondary):** Fixed offsets in `stores.tsv` ignore DST. SYD 39600 is only right in the southern summer (Oct–Apr); LON 0 is wrong in BST. Not a cause of the reported 2026-12-03 error, but a correct fix may need a timezone database (e.g. `TZ=Australia/Sydney` with `date`) instead of a fixed offset. Test: compare a non-DST date such as 2026-07-01 once the fix lands.
- **H3 (minor):** `: "${offset:=0}"` silently defaults unknown stores to UTC. Test: `sh bin/report.sh XXX 1796256000` should fail, but currently prints a window with no error.

## Open questions

- **Magnitude mismatch.** The log reports SYD total=141236.17 for 48 rows; the data file gives 2106.81 (current) / 2192.90 (fixed) for the same 48-row count. Either the log came from a different/larger `sales.tsv` (the log has ~2400 lines and rows up to `row=002192`, while `sales.tsv` has 431 rows), or the log amounts are not comparable. Unresolved: which dataset the till figure comes from. The next agent should confirm with the same data source before concluding the fix is complete.
- Whether the "till" figure the finance team quotes matches local-day semantics (local midnight to next) rather than some other cut-off. The README supports local midnight.
- The log's `window` line format (`tz_offset=`) differs from the current script, so the version that produced the log is unknown. Git history was not inspected.

## Where to look first

1. `lib/window.sh` lines 4–8: the offset is read and discarded; this is the bug. Fix here.
2. `bin/report.sh` lines 9–11: consumes the window; logs it on stderr, which is useful for verification. No change needed unless the convention (UTC midnight argument) changes.
3. `data/stores.tsv`: offsets; check whether SYD sign/value is right for the intended semantics (it is for December).
4. `README.md` lines 3–5: documents the intended local-midnight semantics.

## Not examined

- Git history (`.git`): not read in detail; `.git/logs/HEAD` only exists as a single commit `task t6_timezone`. Not needed for the diagnosis.
- The bulk of `logs/report.log` (about 2400 lines): searched for WARN/window/SYD/tz lines only; the ETL `row=... ok` and `DEBUG sum partial=` lines were not analysed, because they do not bear on the window logic.
- No commands were run that modify the repo; nothing was executed through `bin/report.sh` itself (the shell was limited to read/awk), so H1 is verified by reading plus an independent awk recomputation, not by running the script.
