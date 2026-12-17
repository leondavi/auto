# Findings

**Summary:** The cause is proven. `lib/import.sh` puts the export's DD/MM fields into the ISO date in the wrong order, so it writes YYYY-DD-MM instead of YYYY-MM-DD. The date checker in `lib/dates.sh` works correctly and should not be changed. The fix is one line in `lib/import.sh`.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `split($1, d, "/")` on `D/M/YYYY` gives d[1]=day, d[2]=month, d[3]=year. The line prints them as year-day-month. It should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` (The README says the same at README.md:8-9.) This confirms the intended order.
3. `logs/remind.log` (2026-12-01 run) — `REMIND 2026-02-12 Sprint planning` (the export says 2/12/2026) and `ERROR dates: invalid date 2026-15-12 (month 15)`. Days 1–12 come out as wrong dates in Feb–Sep ("don't look right"). Days 13 and above are rejected as invalid.
4. I reproduced this with `sh bin/remind.sh imports/team-december.csv` and got the same output as the log.
5. The `--iso` path (`bin/remind.sh:9`) skips import.sh. The Nov 29 error `invalid date 2026-11-31` is a real bad date in personal.txt, so `lib/dates.sh` is behaving correctly.

## Hypotheses
None open. Expected result after the fix: 6 reminders, 2026-12-02/04/09/15/24/31, and no errors.

## Open questions
- `personal.txt` is not in the repo, so I could not re-run the `--iso` path. It does not use import.sh, so the fix cannot affect it.

## Where to look first
- `lib/import.sh:11`: swap `d[1]` and `d[2]`. Leave `dates.sh` and `schedule.sh` alone. They are correct, and the `--iso` path relies on them.

## Not examined
Nothing else. The repo is only 4 small scripts, and I read all of them.
