# Findings: December calendar reminders

## Summary

The December team-calendar export is parsed with day and month swapped. `lib/import.sh` reads `DD/MM/YYYY` correctly into `d[1]`=day, `d[2]`=month, but its `printf` writes `d[3]-d[1]-d[2]`, producing `YYYY-DD-MM`. Days 1–12 then come out as a wrong but valid month (e.g. `2026-02-12`), and days 13–31 become invalid months (`2026-15-12`), which `lib/dates.sh` rejects. The bug is in `lib/import.sh`, not in the validator or the scheduler. Nothing was changed in the repo.

## Observations

1. **Root cause: field order in the ISO output (most important).** `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   The comment on `lib/import.sh:2-3` and the README (line 8-9) say the export is `DD/MM/YYYY` (day/month/year), so the correct order is `d[3], d[2], d[1]`. The current order writes the day into the month slot.

2. **Log confirms the swap.** `logs/remind.log`, lines 16–23 (the 2026-12-01 run of `sh bin/remind.sh imports/team-december.csv`):
   - `REMIND 2026-02-12 Sprint planning` (input `2/12/2026`; correct date is 2026-12-02)
   - `REMIND 2026-04-12 Dentist` (input `4/12/2026`; correct is 2026-12-04)
   - `REMIND 2026-09-12 Quarterly review` (input `9/12/2026`; correct is 2026-12-09)
   - `ERROR dates: invalid date 2026-15-12 (month 15)` (input `15/12/2026`)
   - `ERROR dates: invalid date 2026-24-12 (month 24)` (input `24/12/2026`)
   - `ERROR dates: invalid date 2026-31-12 (month 31)` (input `31/12/2026`)
   This matches the report: three "wrong-looking" reminders and three rejected ones.

3. **Input data.** `imports/team-december.csv`, lines 1–7:
   ```
   date,text
   2/12/2026,Sprint planning
   4/12/2026,Dentist
   9/12/2026,Quarterly review
   15/12/2026,Office party
   24/12/2026,Send gifts
   31/12/2026,Year-end backups
   ```
   Expected after the fix (day/month swap corrected): `2026-12-02`, `2026-12-04`, `2026-12-09`, `2026-12-15`, `2026-12-24`, `2026-12-31`. All six are valid December dates, so all six should be emitted.

4. **Validator is fine for ISO input.** `lib/dates.sh:5-20` (`valid_iso`) and `:23-29` (`days_in_month`) correctly reject month 15/24/31 and accept real dates. The `--iso` path (`bin/remind.sh:7-9`) bypasses `import.sh` entirely, and the log shows it working for `personal.txt` lines (e.g. `2026-11-30`), so changing `import.sh` alone should not affect `--iso` users.

5. **Pipeline.** `bin/remind.sh:11` runs `sh lib/import.sh "$@" | sh lib/schedule.sh`. `lib/schedule.sh:8` calls `valid_iso` on each line and prints `REMIND` lines only for valid ones. So the import output format (`YYYY-MM-DD text`) is the contract between the two stages.

6. **Unrelated older error.** `logs/remind.log:10` (`2026-11-29 ... ERROR dates: invalid date 2026-11-31 (day 31)`) is from an earlier `personal.txt` run and reflects a genuinely invalid date in that file. It is not part of this bug. `personal.txt` is not in the repo, so it was not examined.

## Hypotheses

- **H1 (strong, supported by the log):** the argument order `d[3], d[1], d[2]` in `lib/import.sh:11` should be `d[3], d[2], d[1]` (year, month, day). Test: run `sh lib/import.sh imports/team-december.csv` and check that `2/12/2026,Sprint planning` becomes `2026-12-02 Sprint planning`; then `sh bin/remind.sh imports/team-december.csv` should emit six `REMIND 2026-12-xx` lines with no `ERROR` lines.
- **H2 (less likely):** `lib/dates.sh` leading-zero stripping (`m=${m#0}`, `d=${d#0}`, lines 11) could misbehave on `00`, but this is not triggered by the data and is not part of the report.

## Open questions

- Whether any previously working export used `MM/DD/YYYY` (US order) and would break under a DD/MM fix. The README (lines 8–9) and the `import.sh` comment (line 2–3) both say DD/MM/YYYY, and the `2026-11-xx` log entries use ISO input only, so there is no evidence of a US-format export. The owner should confirm.
- Whether the expected output format should keep zero-padding for day/month (current `%02d` does this, and `valid_iso` requires it, so it should stay).
- Whether the `imports/` glob used in README line 5 (`imports/*.csv`) would pick up other files. Only `team-december.csv` is present.

## Where to look first

- `lib/import.sh:11` — the single line with the fault. Fix the argument order here.
- `lib/import.sh:2-3` — the comment that documents DD/MM/YYYY; keep it consistent with the fix.
- `logs/remind.log:15-23` — the evidence trail for the December run.
- `imports/team-december.csv` — the input to use for verification.

## Not examined

- `.git` history: the repo has one commit (`57c7679 task t3_elsewhere`), so there is no earlier version of `import.sh` to compare against.
- `personal.txt` and other `--iso` inputs: not present in the repo; the log is the only evidence of them.
- CRLF/quoting edge cases in the CSV (e.g. text containing commas or `\r`): the input has none visible, and `import.sh` takes everything after the first comma as text, so this is not expected to matter here.
- No commands were run; the analysis is by reading the files and the log. The awk `printf` behaviour is standard; I did not run the script, so the fix is untested.
