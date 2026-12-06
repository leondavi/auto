# Findings

- **Summary:** Proven, reproduced. `lib/import.sh` swaps day and month when converting the DD/MM/YYYY export to ISO, so 2/12/2026 becomes 2026-02-12 (wrong but valid) and 15/12/2026 becomes 2026-15-12 (rejected). The fix belongs in `lib/import.sh:11` only. `lib/dates.sh` and `lib/schedule.sh` are correct and should not change.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. The fields come from `split($1, d, "/")` on DD/MM/YYYY, so d[1]=day and d[2]=month. The ISO output therefore prints day where the month goes. It should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` The README (lines 8-9) says the same thing ("day/month/year"). That confirms the intended order.
3. Reproduced with `sh bin/remind.sh imports/team-december.csv`. The output matches `logs/remind.log` for 2026-12-01: `REMIND 2026-02-12 Sprint planning`, `REMIND 2026-04-12 Dentist`, `REMIND 2026-09-12 Quarterly review`, then `ERROR dates: invalid date 2026-15-12 (month 15)` (and the same for 24 and 31). Those three REMIND lines are the ones that "don't look right": they should be 2026-12-02, 2026-12-04 and 2026-12-09.
4. `logs/remind.log` (2026-11-29): `ERROR dates: invalid date 2026-11-31 (day 31)` comes from the `--iso personal.txt` path. Nov 31 really is an invalid date, so the validator is behaving correctly there. It is unrelated to this bug, so don't "fix" the validator. (`personal.txt` is not in the repo.)
5. `imports/team-december.csv` has no CR characters (I checked with awk). Line endings are not a factor.

## Hypotheses
None open. The cause is proven by reproduction. After the fix, `sh bin/remind.sh imports/team-december.csv` should print 6 REMIND lines dated 2026-12-02, 04, 09, 15, 24 and 31, with no errors.

## Open questions
- Should `import.sh` also guard against non-numeric fields? `%d` turns junk into 0, and `valid_iso` then rejects it as month/day 0. That is acceptable as it is and outside this scope.

## Where to look first
- `lib/import.sh:11`: swap `d[1], d[2]` to `d[2], d[1]`. That one line is the whole fix.
- The `--iso` path (`bin/remind.sh:9`) does not go through `import.sh`, so it is unaffected.

## Not examined
- `personal.txt` is not present, so I could not run the `--iso` path on real data. Its logic doesn't touch `import.sh` anyway.
