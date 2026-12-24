# Findings

- **Summary:** The cause is in `lib/import.sh`. It treats the export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. The fix belongs there. `lib/dates.sh` and `lib/schedule.sh` are correct and only report the bad result. I did not run anything; this comes from reading the code, the CSV and the log.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   - `d[1]` is the first field of the export date, which is the DAY, and it is printed as the month. `d[2]` is the MONTH and is printed as the day.
   - The header comment at `lib/import.sh:3` says: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   - So the order should be `d[3], d[2], d[1]`.
2. `imports/team-december.csv:2`: `2/12/2026,Sprint planning`
   - Every row is in December. Line 5 is `15/12/2026,Office party`, line 6 is `24/12/2026,Send gifts`, and line 7 is `31/12/2026,Year-end backups`.
3. `logs/remind.log:17-22` matches the swap exactly:
   - 2/12 gives `REMIND 2026-02-12 Sprint planning`.
   - 4/12 gives `REMIND 2026-04-12 Dentist`.
   - 9/12 gives `REMIND 2026-09-12 Quarterly review`.
   - 15/12, 24/12 and 31/12 give `ERROR dates: invalid date 2026-15-12 (month 15)`, `2026-24-12 (month 24)` and `2026-31-12 (month 31)`.
   - The three rows that "come out" are the ones whose day is 12 or less. They are valid dates but wrong ones (February, April and September instead of December).
4. `lib/dates.sh:10-11`: `y=${1%%-*}; rest=${1#*-}; m=${rest%%-*}; d=${rest#*-}` and `m=${m#0}; d=${d#0}`
   - The validator is fine for ISO input.
   - The messages at `lib/dates.sh:13` and `:17` are what appear in the log.
5. `bin/remind.sh:9` and `:11`:
   - `--iso` mode pipes straight into `schedule.sh` and does not go through `import.sh`. The pre-Dec-1 log lines (`logs/remind.log:1-14`) used `--iso personal.txt` and worked.
   - The `2026-11-31` error at `logs/remind.log:10` is a genuinely invalid date (November has 30 days) and is correct behaviour. It is not part of this bug.
6. `lib/import.sh:8-10`: the `printf "%04d-%02d-%02d"` formatting already handles missing leading zeros, and `text` is taken after the first comma. Neither needs changing. `lib/import.sh:5` skips the header.

## Hypotheses
- This is a single swapped-argument bug at `lib/import.sh:11`.
- To test it, run `sh bin/remind.sh imports/team-december.csv` before and after the fix.
- Expected after the fix: 6 reminders and 0 errors, with these dates:
  - 2026-12-02
  - 2026-12-04
  - 2026-12-09
  - 2026-12-15
  - 2026-12-24
  - 2026-12-31
- Also run `sh lib/import.sh imports/team-december.csv` on its own to see the ISO lines.

## Open questions
- The log shows `personal.txt` runs, but that file is not in the repo. It is probably outside the repo, or it is gitignored.
- Is any other caller feeding MM/DD data into `import.sh`? I found none; the README says all exports are European.
- Whether a trailing `\r` in CSV lines matters. `team-december.csv` may have CRLF line endings. I did not check, and the log shows no sign of it.

## Where to look first
- `lib/import.sh:11` is the one-line fix.
- Leave `lib/dates.sh` and `lib/schedule.sh` alone. Changing them would risk the `--iso` path that already works.

## Not examined
- I ran no commands, so none of the above is confirmed by execution.
- I did not check git history or look for tests; there is no test directory.
