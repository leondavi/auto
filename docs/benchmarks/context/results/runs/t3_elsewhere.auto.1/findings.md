# Findings: broken reminders from team calendar export

**Summary:** Root cause found and reproduced. `lib/import.sh` converts DD/MM/YYYY dates by swapping day and month: it prints `year-day-month` when it should print `year-month-day`. The fix is a one-line change in `lib/import.sh:11`. `lib/dates.sh` is working correctly and should not be changed.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. After `split($1, d, "/")` on `DD/MM/YYYY`, `d[1]` is the day and `d[2]` is the month. So the code outputs YYYY-DD-MM.
2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` The README agrees: the team calendar writes "day/month/year".
3. `imports/team-december.csv` holds `2/12/2026,Sprint planning` … `31/12/2026,Year-end backups`, which are all December dates.
4. Reproduced with `sh bin/remind.sh imports/team-december.csv`. It gives `REMIND 2026-02-12 Sprint planning`, `REMIND 2026-04-12 Dentist` and `REMIND 2026-09-12 Quarterly review`. These are wrong: they should be 2026-12-02, 2026-12-04 and 2026-12-09. It also gives `ERROR dates: invalid date 2026-15-12 (month 15)` and the same for 24 and 31. This matches logs/remind.log for 2026-12-01 exactly. Both symptoms ("rejected" and "don't look right") come from this one swap.
5. `logs/remind.log` for 2026-11-29 has `ERROR dates: invalid date 2026-11-31 (day 31)`. That run was the `--iso personal.txt` path, which does not go through import.sh. 2026-11-31 really is an invalid date, so `lib/dates.sh` rejected it correctly. **This is not part of the bug.** Do not loosen the validation in `dates.sh`.

## Fix (where it belongs)
In `lib/import.sh:11`, change the arguments to `d[3], d[2], d[1]`. `%02d` already pads single-digit days and months. Expected output after the fix: six REMIND lines dated 2026-12-02, -04, -09, -15, -24 and -31, with 0 errors. The `--iso` path (bin/remind.sh → schedule.sh) is not affected.

## Hypotheses
None open. The cause was reproduced directly.

## Open questions
- `personal.txt` is not in the repo, so the `--iso` path can't be re-run end-to-end. It doesn't use import.sh anyway.
- Edge cases in import.sh such as quoted CSV fields or extra spaces around dates were out of scope. The current CSV has neither.

## Where to look first
- `lib/import.sh`: the bug, line 11.
- To verify: run `sh bin/remind.sh imports/team-december.csv`.

## Not examined
I did not examine the git history (there is a single commit). There are no test files in the repo.
