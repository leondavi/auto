# Findings

- **Summary:** I found the cause. `lib/import.sh` swaps day and month when it converts the DD/MM/YYYY export to ISO. Days 1–12 come out as wrong dates, for example 2/12 becomes 2026-02-12. Days 13 and up come out with an impossible month and get rejected. The fix belongs in `lib/import.sh:11`. Nothing else needs to change.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` puts d[1] (the day) in the month slot. It should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` This confirms the format. `%02d` already pads single digits.
3. `logs/remind.log:17` — `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning`. This is the "don't look right" output. The CSV line is `2/12/2026,Sprint planning` (`imports/team-december.csv:2`).
4. `logs/remind.log:20` — `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)`. Lines 21–22 show the same for days 24 and 31.
5. `lib/dates.sh` and `lib/schedule.sh` work correctly. The `--iso` path (`bin/remind.sh:9`) skips import.sh, so the fix does not affect it.
6. `logs/remind.log:10` — `ERROR dates: invalid date 2026-11-31 (day 31)`. This comes from the user's own personal.txt data and is correctly rejected. It predates the export and is not part of this bug.

## Hypotheses
None open. To check the fix, run `sh bin/remind.sh imports/team-december.csv`. You should get 6 REMIND lines dated 2026-12-02, 04, 09, 15, 24 and 31, with no errors.

## Open questions
- personal.txt is not in the repo, so the `--iso` path can't be re-run. It does not depend on import.sh anyway.

## Where to look first
- `lib/import.sh:11`: swap to `d[3], d[2], d[1]`.

## Not examined
- README.md, which I did not read.
