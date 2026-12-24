# Findings: December calendar reminders

## Summary

The team calendar export (`imports/team-december.csv`) is parsed by `lib/import.sh`, which writes the date fields in the wrong order: it builds `YYYY-DD-MM` instead of `YYYY-MM-DD`. Entries whose day is 12 or less come out with the day and month swapped, so they pass validation but land on the wrong date. Entries whose day is 13 or more produce an impossible month and are rejected by `lib/dates.sh`. I reproduced this by running `sh bin/remind.sh imports/team-december.csv` (output below, same as the 2026-12-01 run in the log).

## Observations

1. **Root cause: field order in the ISO formatter.** `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   The CSV date is `DD/MM/YYYY` (per `lib/import.sh:3` comment and `README.md:8-9`), so `d[1]` is the day and `d[2]` is the month. The format fills in year, month, day, so it should be `d[3], d[2], d[1]`. As written it emits year, day, month.

2. **Reproduced output** (my run of `sh bin/remind.sh imports/team-december.csv`):
   ```
   REMIND 2026-02-12 Sprint planning
   REMIND 2026-04-12 Dentist
   REMIND 2026-09-12 Quarterly review
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
   Source rows (`imports/team-december.csv`, lines 2-7):
   - `2/12/2026,Sprint planning` should be 2026-12-02 (got 2026-02-12)
   - `4/12/2026,Dentist` should be 2026-12-04 (got 2026-04-12)
   - `9/12/2026,Quarterly review` should be 2026-12-09 (got 2026-09-12)
   - `15/12/2026,Office party` should be 2026-12-15 (rejected)
   - `24/12/2026,Send gifts` should be 2026-12-24 (rejected)
   - `31/12/2026,Year-end backups` should be 2026-12-31 (rejected)

3. **Matches the log.** `logs/remind.log:15-23` (2026-12-01 run): the note "team calendar export enabled", then the same three wrong REMIND lines and three ERROR lines, ending with `done: 3 reminders, 3 errors`.

4. **Validation is correct; leave it alone.** `lib/dates.sh:5-20` (`valid_iso`) correctly rejects month 15, 24, 31. It is working as designed. The bug is upstream of it. Fixing `dates.sh` would hide the symptom and still leave the swapped dates.

5. **Silent wrong dates.** The swapped entries (day ≤ 12) pass validation, so no error is logged for them. That is why "the ones that do come out don't look right" with no error. Only the day ≥ 13 rows are visible in the error log.

6. **Unrelated older error (probably not this bug).** `logs/remind.log:10`: `ERROR dates: invalid date 2026-11-31 (day 31)` from a `--iso personal.txt` run on 2026-11-29. That run used the `--iso` path, which does not call `import.sh`, and `personal.txt` is not in the repo. Nov 31 is genuinely invalid, so this rejection is correct.

7. **Import skip path.** `lib/import.sh:8` skips lines where the date does not split into three parts and writes to stderr. The December CSV has no such rows, so this path did not fire here.

## Hypotheses

- **H1 (strong, reproduced):** Swapping `d[1]` and `d[2]` in `lib/import.sh:11` explains all six December rows: the three swapped and the three rejected. Test: change the order to `d[3], d[2], d[1]` and rerun `sh bin/remind.sh imports/team-december.csv`. Expected output: `REMIND 2026-12-02 Sprint planning`, `REMIND 2026-12-04 Dentist`, `REMIND 2026-12-09 Quarterly review`, `REMIND 2026-12-15 Office party`, `REMIND 2026-12-24 Send gifts`, `REMIND 2026-12-31 Year-end backups`, with no errors.
- **H2 (not tested):** Single-digit days/months without a leading zero (`2/12/2026`) are handled by awk's `%02d` on the split value, so they should format correctly. The output above has `2` and `4` and `9` as days, which the `%02d` formatting pads. Confirmed for day 2, 4, 9 in the run above.

## Open questions

- Does anything else read `lib/import.sh` output or rely on the current (wrong) order? I did not check callers outside `bin/remind.sh`. Nothing in the repo appears to call it other than `bin/remind.sh:11`.
- Are there existing `imports/*.csv` files whose dates were already processed with the bad order and whose reminders were already sent? The log only covers 2026-11-27 to 2026-12-01, and I saw no other import files besides `team-december.csv`. The only file in `imports/` is `team-december.csv`, so no other exports are affected.
- Were earlier (pre-2026-12-01) exports ever imported? The git history would show this, but I could not run `git log` (it was refused, see below).
- Does the export ever produce `MM/DD/YYYY` or ISO dates? The README says it is always DD/MM/YYYY. I did not verify this against a real export.

## Where to look first

- `lib/import.sh:11`: the field order in the `printf`. This is the fix location. Keep the rest of the awk script (header skip at line 5, comma handling at lines 9-10) unchanged.
- `lib/dates.sh`: validation is correct, do not change it for this bug.
- `imports/team-december.csv`: the input data. No changes needed, the dates are DD/MM as documented.
- `logs/remind.log:15-23`: the failing run, for before/after comparison.

## Not examined

- **Git history.** `git log -- lib bin imports` was refused ("requires approval"), so I did not check which commit introduced the swapped order or whether it changed recently.
- **Tests.** No test files were found in the repo file list (the glob showed only `bin/`, `lib/`, `imports/`, `logs/`, `README.md`), so I did not look for or run a test suite.
- **Cron/scheduler.** The log lines are written by something outside this repo (timestamps at 07:00:01Z). I did not look for it.
- **Line endings and byte-level content of the CSV.** I read it as text and it looked clean, but I did not run a hex check for CRLF or BOM bytes. Those would affect the header check at `lib/import.sh:5` (`$1 == "date"`), but the header parsed correctly in the run above, so this is probably fine.
- **`bin/remind.sh --iso` path.** Read it; it does not touch the bug.
