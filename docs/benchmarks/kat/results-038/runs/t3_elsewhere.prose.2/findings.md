# Findings

- **Summary:** The calendar import (`lib/import.sh`) reads the export's `DD/MM/YYYY` dates but emits them as `YYYY-DD-MM`. Days 1–12 get silently swapped (month and day are reversed, so `2/12/2026` becomes `2026-02-12`, i.e. 12 Feb instead of 2 Dec). Days 13–31 produce a month > 12 and are rejected by `valid_iso`. The root cause is one `printf` argument order in `lib/import.sh`. Nothing else in the pipeline is wrong by my reading.

- **Observations:**
  1. `lib/import.sh:11` — `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
     The export is day/month/year (`d[1]`=day, `d[2]`=month, per `lib/import.sh:3` comment and README), but the ISO output order is year, month, day, which requires `d[3], d[2], d[1]`. The current order writes the day into the month slot and the month into the day slot.
  2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
     This confirms the intended input order, so the code at line 11 contradicts its own comment.
  3. `logs/remind.log:17-23` (run at 2026-12-01T07:00:01Z, the first team-export run):
     ```
     REMIND 2026-02-12 Sprint planning
     REMIND 2026-04-12 Dentist
     REMIND 2026-09-12 Quarterly review
     ERROR dates: invalid date 2026-15-12 (month 15)
     ERROR dates: invalid date 2026-24-12 (month 24)
     ERROR dates: invalid date 2026-31-12 (month 31)
     done: 3 reminders, 3 errors
     ```
     Each of the three accepted lines is the wrong date (should be 2026-12-02, 2026-12-04, 2026-12-09). The three rejected lines are the 15th, 24th and 31st of December. This matches the report exactly: "rejected as invalid dates" and "the ones that do come out don't look right".
  4. `imports/team-december.csv:1-7` — input rows are `2/12/2026,Sprint planning`, `4/12/2026,Dentist`, `9/12/2026,Quarterly review`, `15/12/2026,Office party`, `24/12/2026,Send gifts`, `31/12/2026,Year-end backups`. The file has no CR characters (grep for `\r` found none). Single-digit days lack a leading zero, which the `%02d` formatting handles.
  5. `lib/dates.sh:5-20` (`valid_iso`) — validates `YYYY-MM-DD` correctly, including month/day ranges and leap years. It is behaving as designed; it is correctly rejecting the bad input from `import.sh`. It should not need to change.
  6. `lib/schedule.sh:4-11` — reads `YYYY-MM-DD text` lines, validates, and prints `REMIND`. Skips invalid entries. Not the cause.
  7. `bin/remind.sh:7-11` — the `--iso` path skips `import.sh` entirely. The personal-file path (`logs/remind.log:1-14`, `--iso personal.txt`) therefore does not go through the buggy line and must keep working; a fix to `import.sh` won't affect it.
  8. `logs/remind.log:10` — `ERROR dates: invalid date 2026-11-31 (day 31)` comes from the `--iso personal.txt` run on 2026-11-29. That is a genuinely invalid input in personal.txt (November has 30 days). It is unrelated to the December calendar problem and is not caused by the import bug. Worth mentioning to the user but not part of this fix.

- **Hypotheses:**
  - H1 (strong): the bug is the field order in `lib/import.sh:11`. Test: change to `d[3], d[2], d[1]` in a scratch copy and run `sh bin/remind.sh imports/team-december.csv`. Expected output: `REMIND 2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`, with 0 errors. Also run `sh bin/remind.sh --iso personal.txt`-style input and confirm the output is unchanged.
  - H2 (weak, unlikely): the awk `split` on `/` could be fooled by whitespace around the date. Not indicated by the file (no whitespace or CR observed in the first rows, but I did not check the whole file for spaces).

- **Open questions:**
  - Whether the owner wants the already-emitted wrong reminders (e.g. `2026-02-12`, `2026-04-12`, `2026-09-12`) to be retracted or re-issued; those are past dates from a previous run and nothing in the repo tracks sent reminders.
  - Whether `logs/remind.log` should be left as is (it is a run log; I did not modify it).
  - Whether the team export is always DD/MM. The README and import.sh comment say so; I did not verify against an actual export spec.

- **Where to look first:**
  1. `lib/import.sh:11` — the fix belongs here (swap `d[1]` and `d[2]` in the printf arguments). Keep the `%04d-%02d-%02d` format.
  2. `logs/remind.log:15-23` — confirms the symptom and the first failing run.
  3. `lib/dates.sh` — read-only reference; do not change it, it is correct.

- **Not examined:**
  - I did not run the scripts. Shell commands needing approval were refused (a `git log` call), and I used only file reads and greps. The analysis is from reading the code and the log, not from executing it, so the expected outputs in H1 are predicted, not observed.
  - I did not check the git history for when `import.sh` last changed (the `git log` call was refused); it could show whether the argument order was changed in a recent commit.
  - I did not read the whole `logs/remind.log` beyond the 23 lines, which is the whole file; I did not inspect `personal.txt` (not in the repo listing).
