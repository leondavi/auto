# Findings

## Summary
The calendar export importer swaps day and month. `lib/import.sh` reads the export's `DD/MM/YYYY` dates but emits them as `YYYY-MM-DD` with day and month in the wrong positions. That produces wrong-but-valid dates (for example 4/12 becomes 2026-04-12 instead of 2026-12-04) and invalid ones whenever the day is 13 or more (for example 15/12 becomes month 15). The fix belongs in `lib/import.sh`, not in the validator or the scheduler. No repository file was changed.

## Observations

1. **Root cause, the printf argument order is wrong.** `lib/import.sh:7` splits the date into `d[1]` (day), `d[2]` (month), `d[3]` (year). `lib/import.sh:11` then prints them in the order year, `d[1]`, `d[2]`:
   ```
   printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text
   ```
   The format is YYYY-MM-DD, so it should be `d[3], d[2], d[1]`. The header comment at `lib/import.sh:3` says the export is DD/MM/YYYY, which matches this reading.

2. **The log confirms the swap.** `logs/remind.log:17-22` (run at 2026-12-01T07:00:01Z):
   ```
   REMIND 2026-02-12 Sprint planning      <- source 2/12/2026 (2 Dec)
   REMIND 2026-04-12 Dentist              <- source 4/12/2026 (4 Dec)
   REMIND 2026-09-12 Quarterly review     <- source 9/12/2026 (9 Dec)
   ERROR dates: invalid date 2026-15-12 (month 15)   <- source 15/12/2026
   ERROR dates: invalid date 2026-24-12 (month 24)   <- source 24/12/2026
   ERROR dates: invalid date 2026-31-12 (month 31)   <- source 31/12/2026
   ```
   The three "wrong-looking" reminders are the valid-but-swapped ones. The three errors are the ones whose day is 13 or higher, so the swapped value lands in the month slot and fails `valid_iso`.

3. **Source data**, `imports/team-december.csv:2-7`. All six rows are DD/MM/YYYY with no leading zeros:
   ```
   2/12/2026,Sprint planning
   4/12/2026,Dentist
   9/12/2026,Quarterly review
   15/12/2026,Office party
   24/12/2026,Send gifts
   31/12/2026,Year-end backups
   ```
   Expected ISO output after the fix: 2026-12-02, 2026-12-04, 2026-12-09, 2026-12-15, 2026-12-24, 2026-12-31.

4. **Validator is not the problem.** `lib/dates.sh:5-20` (`valid_iso`) correctly checks month 1-12 and day 1-days_in_month for ISO input. It rejects the bad dates and lets the good ones through. `lib/dates.sh:27` (`days_in_month`) is correct, including the leap-year rule. The log's "ERROR dates" lines come from this function doing its job.

5. **Scheduler is not the problem.** `lib/schedule.sh:6-9` splits the line on the first space and prints `REMIND <date> <text>`. It just passes through what import produced.

6. **Pipeline.** `bin/remind.sh:11` runs `lib/import.sh "$@" | lib/schedule.sh` for CSV input. `--iso` input (`bin/remind.sh:9`) skips import. Any `--iso` input is therefore unaffected by an import-only fix.

7. **Older log entries are not related.** `logs/remind.log:10` (2026-11-29, `2026-11-31`) comes from the `--iso personal.txt` path. The day really is invalid there, so that error is correct behaviour and not part of the bug. The `personal.txt` runs at `logs/remind.log:1-14` all succeed, which means the `--iso` path already works.

## Hypotheses

- **H1 (strong, consistent with all evidence):** swapping `d[1]` and `d[2]` at `lib/import.sh:11` causes every reported symptom. Test: change the printf to `d[3], d[2], d[1]` and run `sh bin/remind.sh imports/team-december.csv`. Expect six `REMIND 2026-12-xx` lines, zero errors. Also run `sh bin/remind.sh --iso` on a file of known good ISO dates and confirm the output is unchanged (regression check for "don't break what works").
- **H2 (minor, not seen in the data):** `lib/import.sh:7` uses `split` with no check that day and month are digits. Entries such as `2/12/2026 ` with trailing spaces, or a CRLF line ending, would keep stray characters in the date or text. The current CSV has neither, so this is not the reported bug.

## Open questions

- Is the export always DD/MM/YYYY? The README (`README.md:8`) says yes ("the European way"). The export was only checked against this one file. If a future export used MM/DD, the fix would need a separate switch. I have no evidence of that.
- Should the log's "invalid date" entries be re-run after the fix? The log has no record of the skipped entries' text being replayed, so the 15/12, 24/12, and 31/12 reminders are missing from the December run. Whether a re-run is needed is a call for the user.

## Where to look first

1. `lib/import.sh:11` is the one line to change. It needs `d[3], d[2], d[1]`.
2. `lib/import.sh:3` is the header comment that says DD/MM/YYYY. It is already correct and should not change.
3. `logs/remind.log:15-23` shows the failing run and the exact swapped output, useful for checking the fix.

## Not examined

- I did not run the scripts. The analysis is from reading the code and the log, plus a manual check of the awk arithmetic against the CSV. The next agent should run the command in H1 to confirm.
- I did not inspect `.git` history for when `lib/import.sh` changed. Commit `df5be83` is the only commit listed in the session's git status. Running `git log -p lib/import.sh` would show whether the argument order changed recently.
- I did not check the `--iso` path beyond the log, or any tests. The repository has no test directory in the file listing.
