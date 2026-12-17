# Findings: December calendar reminders

## Summary

The bug is in the CSV-to-ISO conversion in `lib/import.sh`. It writes the day and month fields in the wrong order: it emits `YYYY-DD-MM` where `YYYY-MM-DD` is expected. That explains both symptoms: dates with day ≤ 12 come out valid but wrong (day and month swapped), and dates with day > 12 are rejected as invalid months. The fix belongs in `lib/import.sh`, not in the validator or the scheduler.

## Observations

1. **The printf swaps day and month** (most important). `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   The export is DD/MM/YYYY (per the comment at `lib/import.sh:3` and `README.md:8-9`), so `d[1]` is the day and `d[2]` is the month. The output order should be `d[3], d[2], d[1]`. The current order produces year-day-month.

2. **Log matches the swap exactly.** `logs/remind.log:17-22`:
   - `REMIND 2026-02-12 Sprint planning` (source `2/12/2026` → should be 2026-12-02)
   - `REMIND 2026-04-12 Dentist` (source `4/12/2026` → should be 2026-12-04)
   - `REMIND 2026-09-12 Quarterly review` (source `9/12/2026` → should be 2026-12-09)
   - `ERROR dates: invalid date 2026-15-12 (month 15)` (source `15/12/2026` → should be 2026-12-15)
   - `ERROR dates: invalid date 2026-24-12 (month 24)` (source `24/12/2026` → should be 2026-12-24)
   - `ERROR dates: invalid date 2026-31-12 (month 31)` (source `31/12/2026` → should be 2026-12-31)

3. **Source data**, `imports/team-december.csv:1-7`:
   ```
   date,text
   2/12/2026,Sprint planning
   4/12/2026,Dentist
   9/12/2026,Quarterly review
   15/12/2026,Office party
   24/12/2026,Send gifts
   31/12/2026,Year-end backups
   ```
   Days and months have no leading zeros (the import code comment at `lib/import.sh:3` says this is expected). All six rows are December 2026 and should be valid after the fix. The 'Office party', 'Send gifts' and 'Year-end backups' entries are missing from the log entirely, because they were rejected on the validator path.

4. **Validator is not the problem.** `lib/dates.sh:5-20` (`valid_iso`) correctly rejects month 15/24/31 and checks day against `days_in_month`. It strips leading zeros (`m=${m#0}`) and handles the no-leading-zero case. It only sees what import produces, so it is working as intended.

5. **Scheduler is not the problem.** `lib/schedule.sh:6-9` splits on the first space and passes the date to `valid_iso`. It has no date logic of its own.

6. **Entry point.** `bin/remind.sh:11` runs `lib/import.sh` then `lib/schedule.sh` for CSV input. The `--iso` path (`bin/remind.sh:9`) skips import entirely. So the bug only affects calendar exports, which matches the report ("since the team calendar export was switched on"). The personal.txt run (`logs/remind.log:1-14`) is unaffected and should keep working.

7. **Earlier, unrelated error in the log.** `logs/remind.log:10` shows `invalid date 2026-11-31 (day 31)` from the `--iso` personal.txt run on 2026-11-29. That is a real invalid date in personal.txt (November has 30 days), not part of this bug. Do not "fix" it by changing the validator.

## Hypotheses

- **H1 (strong, consistent with all evidence):** the field order in `lib/import.sh:11` is wrong. Test: change the printf to `d[3], d[2], d[1]` and run `sh bin/remind.sh imports/team-december.csv`. Expected output: six valid lines, `REMIND 2026-12-02 Sprint planning` through `REMIND 2026-12-31 Year-end backups`, and zero ERROR lines.
- **Regression check for the fix:** run `sh bin/remind.sh --iso personal.txt` (or the equivalent in `logs/remind.log:2-3`, which should give `REMIND 2026-11-27 Pay rent` and `REMIND 2026-11-30 Renew passport`) before and after the change, and confirm the output is identical. Also check that the 2026-11-31 error on personal.txt still appears, since that is correct behaviour.

## Open questions

- Is the export always DD/MM/YYYY? The README and import comment say so, but I only have one sample file. If some exports are MM/DD, the fix would need a per-file format, which is out of scope unless the user says so.
- Does the team calendar ever emit zero-padded dates or ISO dates? The import code would break on a field like `2026-12-02` (`split` on `/` gives n=1 and the row is skipped with a stderr message). Not seen in the sample.
- Are CRLF line endings present in the CSV? I did not check the bytes. A trailing `\r` would end up in the reminder text, not the date, so it would not cause the reported errors.

## Where to look first

1. `lib/import.sh:11`: the printf argument order. This is the bug.
2. `lib/import.sh:3`: the comment that states the export format (DD/MM/YYYY). Confirms the intended order.
3. `logs/remind.log:15-23`: the December run, showing the swapped and rejected dates.
4. `imports/team-december.csv`: the input that reproduces the problem.

## Not examined

- `git log` / diff history. The repo has a single commit (`ed62a12 task t3_elsewhere`), so there is no earlier version to compare against.
- `imports/*.csv` other than `team-december.csv`. The Glob found only this one export.
- `personal.txt`. The log shows it was processed, but the file is not in the repo listing, so I did not read it.
- Whether any tests exist. None were found in the Glob output.
- No commands were run. I worked from reading the source and the log, and did not execute the scripts. The expected output in Hypothesis H1 is derived by hand from the code, not from a run.
