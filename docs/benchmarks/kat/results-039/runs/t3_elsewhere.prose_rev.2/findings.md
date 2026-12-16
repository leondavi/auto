# Findings

**Summary:** The bug is in `lib/import.sh`, which treats the export's DD/MM/YYYY dates as MM/DD. Day and month are swapped in the ISO output. Validation (`lib/dates.sh`) and `lib/schedule.sh` behave correctly. I read the code and the log but did not run anything.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   This puts field 1 (the day in DD/MM/YYYY) in the month slot and field 2 (the month) in the day slot.
   The header comment at `lib/import.sh:3` says `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`, so the code contradicts its own comment.
2. `logs/remind.log:17-22` match the swap exactly.
   - `2/12/2026` gives `REMIND 2026-02-12 Sprint planning`. It should be 2026-12-02.
   - `4/12/2026` gives `2026-04-12` and `9/12/2026` gives `2026-09-12`. These are the "come out but look wrong" entries. They are valid dates, so nothing flags them.
   - `15/12`, `24/12` and `31/12` give `2026-15-12`, `2026-24-12` and `2026-31-12`. These are rejected with "month 15", "month 24" and "month 31".
   - `logs/remind.log:20`: `ERROR dates: invalid date 2026-15-12 (month 15)`.
3. `imports/team-december.csv:2-7` has the data `2/12/2026 … 31/12/2026`. It is unambiguous DD/MM, with all dates in December. Days and months have no leading zeros.
4. `README.md:8-9` documents that "The team calendar … writes dates the European way (day/month/year)". This confirms the intended format.
5. `lib/dates.sh:5-20` (`valid_iso`) is correct. It strips leading zeros with `m=${m#0}; d=${d#0}` and checks the day against `days_in_month`, which handles leap years.
   - `logs/remind.log:10` shows it rejecting 2026-11-31, which is the expected behaviour.
6. `lib/schedule.sh:8-10` only validates, then prints `REMIND`. It is fine. Invalid dates are skipped, and the error goes to stderr.
7. `bin/remind.sh:7-12` has two paths.
   - `--iso` bypasses `import.sh` and goes straight to `schedule.sh`. This is the path used before 2026-12-01, and it is unaffected by the bug.
   - The CSV path goes through `import.sh`, and only that path is broken.

## Hypotheses
- **Cause (high confidence):** the argument order at `lib/import.sh:11` is wrong. The fix is `d[3], d[2], d[1]`, giving year, month, day.
- **Test:** run `sh bin/remind.sh imports/team-december.csv`. The expected output is six reminders, 2026-12-02, 12-04, 12-09, 12-15, 12-24 and 12-31, with no errors.
- **Regression check:** `sh bin/remind.sh --iso <file>` must be unchanged. Running `sh lib/import.sh imports/team-december.csv` alone shows the ISO lines before validation.

## Open questions
- Whether other export files exist or are planned with a different format. Only `imports/team-december.csv` is in the repo.
- Whether the team export may later use zero-padded or 2-digit-year dates. `%02d` and `%04d` handle padding, but a 2-digit year would give `0026`. This is not currently an issue.
- `personal.txt` was used in earlier log runs but is not in the repo. It is the `--iso` path and should not be affected.

## Where to look first
- `lib/import.sh:11` is the only change needed. Swap `d[1]` and `d[2]`.
- Do not touch `lib/dates.sh`. It is correct, and loosening it would hide real errors such as the 2026-11-31 rejection at `logs/remind.log:10`.

## Not examined
- Git history (a single commit, `d05931b`).
- `.git` internals.
- The sample hooks.
- The real cron or scheduler that produces `logs/remind.log`. It is not in the repo.
