# Findings

- **Summary:** `lib/import.sh` treats the team export's DD/MM/YYYY dates as MM/DD/YYYY. It swaps day and month. That explains both symptoms: day > 12 gives "invalid month" errors, and day <= 12 silently gives wrong dates. The fix belongs in `lib/import.sh`. I did not run anything; this comes from reading the code and the log.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   With `split($1, d, "/")`, d[1] is the day and d[2] is the month in the export format, so the output is YYYY-DD-MM. The header comment at `lib/import.sh:3` says it: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` The code contradicts it.
2. `logs/remind.log:17`: `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning`. The input `2/12/2026` is 2 Dec but came out as 12 Feb. Lines 18 and 19 are also wrong: Dentist 4/12 became 2026-04-12, and Quarterly review 9/12 became 2026-09-12. These are the "come out but don't look right" entries.
3. `logs/remind.log:20`: `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)`. Lines 21 and 22 are the same for 24/12 and 31/12. These are the rejected entries. The validator is behaving correctly on the bad input.
4. `imports/team-december.csv:2`: `2/12/2026,Sprint planning`. All six rows are D/M/YYYY, and none are zero-padded. Rows 5-7 (15/, 24/, 31/) have a first field above 12.
5. `lib/dates.sh:10-11`: `y=${1%%-*}; rest=${1#*-}; m=${rest%%-*}; d=${rest#*-}` and `m=${m#0}; d=${d#0}`. This is correct for padded ISO input, so there is no bug here. `%02d` in import.sh gives padded output, which strips safely, including `08` and `09`.
6. `logs/remind.log:10`: `ERROR dates: invalid date 2026-11-31 (day 31)`. This is a legitimate rejection from before the export was enabled (Nov has 30 days). It comes from the `--iso personal.txt` path and is not part of this bug.
7. `bin/remind.sh:7-12` has two paths. `--iso` goes straight to `schedule.sh` and bypasses `import.sh`. Only the CSV path goes through import.sh, so the personal ISO flow is unaffected by a fix in import.sh.

## Hypotheses
Root cause: swapped arguments at `lib/import.sh:11`. Change it to `d[3], d[2], d[1]`. To test, run `sh bin/remind.sh imports/team-december.csv`. The expected output is:
- 2026-12-02 Sprint planning
- 2026-12-04 Dentist
- 2026-12-09 Quarterly review
- 2026-12-15 Office party
- 2026-12-24 Send gifts
- 2026-12-31 Year-end backups

There should be no errors. Also run `sh bin/remind.sh --iso <file>` to confirm it is unchanged.

## Open questions
- Whether any other CSV exports exist that use MM/DD. Only `imports/team-december.csv` is in the repo, and the README says the team calendar is day/month/year.
- `personal.txt` (the `--iso` input in the log) is not in the repo, so I could not check it.
- `schedule.sh` stdout/stderr and the log's "done: N reminders, M errors" lines are produced by something outside the repo (probably cron). I could not see that wrapper.

## Where to look first
- `lib/import.sh:11`: the one-line fix.
- `README.md:8-10`: confirms DD/MM/YYYY is the intended input, so no doc change is needed.

## Not examined
- `.git` history. There is only one commit, so it is unlikely to help.
- Edge cases in import.sh, such as CSV text containing commas (it handles them with `sub`), CRLF line endings, and quoted fields. They are not related to this report.
- I did not run any scripts.
