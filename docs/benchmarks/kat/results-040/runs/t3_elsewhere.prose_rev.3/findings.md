# Findings

- **Summary:** The CSV importer treats the DD/MM/YYYY export dates as MM/DD/YYYY, so day and month are swapped. This one bug causes both symptoms: the invalid-date errors and the wrong-looking dates. The fix belongs in `lib/import.sh`. I changed nothing, and I did not run any commands.

## Observations

1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   - `d[1]` is the first field of the export date, which is the day. It is printed in the month slot.
   - `d[2]` is the month, and it is printed in the day slot.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   The header comment documents the correct format, so the code contradicts its own comment.
3. `README.md:8`: `Calendar exports come from the team calendar, which writes dates the European`
   The README confirms day/month/year order.
4. `imports/team-december.csv:2-7` has dates such as `2/12/2026`, `15/12/2026`, `24/12/2026` and `31/12/2026`. Every entry is in December, and the day is always the first field.
5. `logs/remind.log:17-22` shows the effect on the 2026-12-01 run:
   - `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning`
   - `2026-12-01T07:00:01Z REMIND 2026-04-12 Dentist`
   - `2026-12-01T07:00:01Z REMIND 2026-09-12 Quarterly review`
   - `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)`
   - `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-24-12 (month 24)`
   - `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-31-12 (month 31)`
   - The three entries with day 12 or less (2, 4 and 9 December) are silently wrong: they come out as February, April and September. These are the "don't look right" ones.
   - The entries with day above 12 (15, 24 and 31 December) are rejected as invalid.
6. `lib/dates.sh` (`valid_iso`, `days_in_month`) looks correct.
   - It validates the month range and the day against the month length, including leap years.
   - `logs/remind.log:10`, `2026-11-29T07:00:01Z ERROR dates: invalid date 2026-11-31 (day 31)`, is a legitimate rejection (November has 30 days) from the `--iso` path. It is not related to this bug.
7. `lib/schedule.sh` only passes valid ISO lines through. `bin/remind.sh:9` (`--iso`) bypasses `import.sh` entirely, so the `--iso` path is unaffected. It worked before 2026-12-01 (see `logs/remind.log:1-14`).

## Hypotheses

- **Cause (high confidence, from reading the code and matching the log output exactly):** swap the arguments in `lib/import.sh:11` to `d[3], d[2], d[1]`.
  - Test: run `sh bin/remind.sh imports/team-december.csv`.
  - Expected: six `REMIND` lines for 2026-12-02, 12-04, 12-09, 12-15, 12-24 and 12-31, and no errors.
- `%02d` with awk string fields handles missing leading zeros (`2` becomes `02`), so no extra padding logic should be needed.

## Open questions

- Is any other export besides the team calendar's DD/MM/YYYY format passed to `import.sh`? Only `imports/team-december.csv` exists, and the README says all exports are European. I assume there is no mixed-format case.
- The log shows `done: N reminders, M errors` lines, but `bin/remind.sh` does not print them. Something outside the repo, probably a cron wrapper, writes them. I did not find it and it does not appear relevant.

## Where to look first

- `lib/import.sh:11`: the one-line fix, swapping `d[1]` and `d[2]`.
- Leave `lib/dates.sh`, `lib/schedule.sh` and `bin/remind.sh` alone. They are correct and the `--iso` path depends on them.
- After the fix, check that `sh bin/remind.sh --iso <file>` still behaves the same.
- Optional: update the log or README only if wanted. Neither is needed.

## Not examined

- I did not run any scripts, so the expected output above is derived from reading the code and the log, not from execution.
- I did not look at git history beyond the single commit shown, since the cause is evident in the current code.
- I did not look for a cron or wrapper outside the repo, because it is out of scope.
