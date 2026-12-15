# Findings

**Summary:** Cause found (not yet confirmed by a fresh run). `lib/import.sh` mixes up day and month when it turns DD/MM/YYYY into ISO, so 2/12/2026 comes out as 2026-02-12. Days of 13 or more then fail as month > 12, and days 1–12 come out as the wrong date. The fix belongs in `lib/import.sh`, not in `lib/dates.sh` or `lib/schedule.sh`.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` — `d[1]` is the day and `d[2]` is the month (the format is DD/MM, see `lib/import.sh:3` `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`), so this prints YYYY-DD-MM.
2. `logs/remind.log` (2026-12-01 run): `REMIND 2026-02-12 Sprint planning`, `REMIND 2026-04-12 Dentist`, `REMIND 2026-09-12 Quarterly review` are wrong dates (they should be 2026-12-02/04/09). `ERROR dates: invalid date 2026-15-12 (month 15)`, plus the same for 24 and 31. That matches the CSV rows `imports/team-december.csv:2-7`.
3. README.md:8-9 says the team calendar writes day/month/year and that `lib/import.sh` converts them, which confirms DD/MM is the intended order.
4. `lib/dates.sh` validation looks right. The earlier `ERROR dates: invalid date 2026-11-31 (day 31)` (2026-11-29, `--iso personal.txt`) is a real invalid date in the user's own input. That is correct behaviour, not part of this bug.

## Fix
In `lib/import.sh:11`, swap the arguments: `d[3], d[2], d[1]`. Expected result for team-december.csv: REMIND 2026-12-02, -04, -09, -15, -24, -31, with 0 errors. The `--iso` path (`bin/remind.sh:9`) does not touch import.sh, so it is unaffected.

## Hypotheses
None open. A minor edge: `%02d` on values like "08" works in awk (numeric conversion is decimal). Also, `sub(/^[^,]*,/...)` keeps any commas in the text, which is fine.

## Open questions
- Should a CSV with a malformed date (n == 3 but not numeric) be rejected in import? That is out of scope.

## Where to look first
`lib/import.sh` (the only bug). Then check by running `sh bin/remind.sh imports/team-december.csv`.

## Not examined
I did not run the pipeline myself; the conclusions come from reading the code and the log. personal.txt is not in the repo.
