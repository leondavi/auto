# Findings

**Summary:** Proven cause: `lib/import.sh` swaps day and month when it turns DD/MM/YYYY into ISO. The fix is a one-line change in `lib/import.sh:11`. `lib/dates.sh` and `lib/schedule.sh` work as intended and should not be changed.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` — after `split($1, d, "/")` on DD/MM/YYYY, d[1] is the day and d[2] is the month. The line puts them in YYYY-DD-MM order.
2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` This confirms the input format, and so does `README.md:8-9` ("day/month/year").
3. I ran `sh bin/remind.sh imports/team-december.csv`. Its output matches the log exactly (`logs/remind.log:17-22`): days ≤12 come out as the wrong date (`REMIND 2026-02-12 Sprint planning` for 2/12/2026). Days >12 are rejected (`ERROR dates: invalid date 2026-15-12 (month 15)`). This accounts for both symptoms in the report.
4. `logs/remind.log:10` — `ERROR dates: invalid date 2026-11-31 (day 31)` comes from the `--iso` path (personal.txt). That is a real invalid date and correctly rejected. It is unrelated to this bug; don't "fix" the validator.

## Fix
In `lib/import.sh:11`, change `d[3], d[1], d[2]` to `d[3], d[2], d[1]`. Expected output: 2026-12-02, 12-04, 12-09, 12-15, 12-24, 12-31, all six accepted. `%02d` already adds the leading zeros. The `--iso` path does not use import.sh, so it is not affected.

## Hypotheses
None open. The cause is reproduced.

## Open questions
- personal.txt (the `--iso` input) is not in the repo, so that path could not be re-run. It does not touch import.sh.
- There are no tests in the repo. Check by running `sh bin/remind.sh imports/team-december.csv`.

## Where to look first
- `lib/import.sh` (the bug).

## Not examined
Nothing significant. All files were read (README, bin/remind.sh, lib/*.sh, the CSV, the log).
