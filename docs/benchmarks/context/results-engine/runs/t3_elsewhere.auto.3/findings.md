# Findings

- **Summary:** Root cause confirmed. `lib/import.sh` swaps day and month when it converts DD/MM/YYYY export dates to ISO. Days above 12 become invalid months, so those entries are rejected. Days of 12 or less turn into the wrong date (for example 2/12 becomes 2026-02-12). The fix goes in `lib/import.sh` only.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. After splitting on `/`, d[1] is the day and d[2] is the month, so this prints YYYY-DD-MM.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` This comment confirms the input order.
3. Running `sh bin/remind.sh imports/team-december.csv` gave:
   ```
   REMIND 2026-02-12 Sprint planning
   REMIND 2026-04-12 Dentist
   REMIND 2026-09-12 Quarterly review
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
4. `lib/dates.sh` (`valid_iso`) and `lib/schedule.sh` work correctly. They rightly reject the wrong dates. The `--iso` path in `bin/remind.sh:9` skips import.sh and is not affected, so leave it alone.

## Fix
Change `lib/import.sh:11` to `d[3], d[2], d[1]`. Then run `sh bin/remind.sh imports/team-december.csv`. You should get 2026-12-02, 12-04, 12-09, 12-15, 12-24 and 12-31, with no errors.

## Hypotheses
None open. The cause was reproduced.

## Open questions
- I did not read `logs/remind.log`. Its errors are assumed to match the repro output.
- The repo has no test suite.

## Where to look first
`lib/import.sh`, line 11.

## Not examined
README.md, which looks like documentation only.
