# Findings

**Summary:** Root cause proven: `lib/import.sh` swaps day and month when it converts DD/MM/YYYY to ISO. The fix belongs in `lib/import.sh:11`. `lib/dates.sh` and `lib/schedule.sh` are correct; leave them alone, because the working `--iso` path depends on them.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. Here d[1] is the day and d[2] is the month, so the output is YYYY-DD-MM. It should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3` documents the input format: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` README.md:8-9 says the same (day/month/year).
3. Reproduced: `sh bin/remind.sh imports/team-december.csv` prints `REMIND 2026-02-12 Sprint planning`, `2026-04-12`, `2026-09-12`, then `ERROR dates: invalid date 2026-15-12 (month 15)`, plus the same error for 24 and 31. This matches `logs/remind.log:17-22`. Days ≤12 come out as wrong dates ("don't look right"). Days >12 are rejected.
4. `imports/team-december.csv:2`: `2/12/2026,Sprint planning`. This should become 2026-12-02.
5. `logs/remind.log:10`: `ERROR dates: invalid date 2026-11-31 (day 31)`. This is from the `--iso` path and is a correct rejection, since Nov 31 does not exist. Not a bug.

## Hypotheses
None open. Swapping the indices at import.sh:11 should produce 2026-12-02, 12-04, 12-09, 12-15, 12-24 and 12-31, with no errors. To test, run `sh bin/remind.sh imports/team-december.csv`.

## Open questions
- There is no test suite or repro.sh in the repo. The `--iso` path can't be re-run because personal.txt isn't in the repo. That path doesn't touch import.sh anyway.

## Where to look first
- `lib/import.sh:11`: the only change needed.

## Not examined
- Edge cases like quoted CSV fields or commas in the text. They are out of scope and not present in the data.
