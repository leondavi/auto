# Findings

**Summary:** Cause found. `lib/import.sh` swaps day and month when it converts DD/MM/YYYY to ISO. The fix is a one-line change in `lib/import.sh:11`. `lib/dates.sh` validation is correct; do not change it.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. After `split($1, d, "/")`, d[1]=day, d[2]=month, d[3]=year. The output therefore comes out as YYYY-DD-MM.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` This confirms the input format.
3. `imports/team-december.csv:2`: `2/12/2026,Sprint planning`. In logs/remind.log this shows as `REMIND 2026-02-12 Sprint planning` (wrong: it should be 2026-12-02). Days ≤12 "work" but give the wrong date. Those are the ones that "don't look right".
4. logs/remind.log: `ERROR dates: invalid date 2026-15-12 (month 15)` (also 24 and 31). Days >12 become months and are rejected by `lib/dates.sh:12-13`.
5. logs/remind.log 2026-11-29: `ERROR dates: invalid date 2026-11-31 (day 31)`, from the `--iso personal.txt` path. This error is correct (Nov 31 does not exist) and existed before the export. Keep this behaviour.

## Fix
Change `lib/import.sh:11` to `d[3], d[2], d[1]`. `%02d` already pads the numbers that lack a leading zero. Expected output: 2026-12-02, 12-04, 12-09, 12-15, 12-24, 12-31, and 0 errors.

## Hypotheses / Open questions
- I did not read `bin/remind.sh` or `lib/schedule.sh`. Check that nothing there compensates for the swapped order, and that the `--iso` path does not go through import.sh.
- I did not run `sh bin/remind.sh imports/team-december.csv` to verify. Run it before and after the fix.

## Where to look first
`lib/import.sh` (the bug), then `bin/remind.sh` (how the CSV and `--iso` inputs are routed).

## Not examined
README.md, lib/schedule.sh, bin/remind.sh. The log and the code were enough to pin down the cause.
