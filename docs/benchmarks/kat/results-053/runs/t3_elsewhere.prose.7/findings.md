# Findings

## Summary

The team calendar CSV is read as day/month/year, but `lib/import.sh` emits the ISO date with the day and month fields swapped. Day-first is the documented format (README.md:8-9), and the log shows it: `15/12`, `24/12` and `31/12` are rejected as "month 15/24/31", so the month slot is getting the day. The fix belongs in `lib/import.sh`, in the `printf` argument order. No other file needs to change.

## Observations

1. **Root cause: field order in the ISO output.** `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `split($1, d, "/")` gives `d[1]` = day, `d[2]` = month, `d[3]` = year (input is DD/MM/YYYY). The output order should be `d[3], d[2], d[1]`. The current order puts the day in the month slot and the month in the day slot.

2. **Log confirms the swap.** `logs/remind.log:17-19` (run at 2026-12-01T07:00:01Z):
   - `REMIND 2026-02-12 Sprint planning`. Input `2/12/2026` should be 2026-12-02. The month and day are swapped, so it is valid but wrong.
   - `REMIND 2026-04-12 Dentist`. Input `4/12/2026` should be 2026-12-04.
   - `REMIND 2026-09-12 Quarterly review`. Input `9/12/2026` should be 2026-12-09.
   These are the "come out but don't look right" entries.

3. **Log shows the rejections.** `logs/remind.log:20-22`:
   - `ERROR dates: invalid date 2026-15-12 (month 15)` (input `15/12/2026`)
   - `ERROR dates: invalid date 2026-24-12 (month 24)` (input `24/12/2026`)
   - `ERROR dates: invalid date 2026-31-12 (month 31)` (input `31/12/2026`)
   These are the "rejected as invalid dates" entries. After the fix they become 2026-12-15, 2026-12-24 and 2026-12-31, which are valid.

4. **Input file.** `imports/team-december.csv:2-7` has the lines `2/12/2026,Sprint planning`, `4/12/2026,Dentist`, `9/12/2026,Quarterly review`, `15/12/2026,Office party`, `24/12/2026,Send gifts`, `31/12/2026,Year-end backups`. All six are December 2026 in DD/MM/YYYY. The header `date,text` is skipped at `lib/import.sh:5`.

5. **Validator is fine.** `lib/dates.sh:5-20` (`valid_iso`) correctly rejects month 15/24/31 and checks days against `days_in_month`. It receives what import produces, so it reports the symptom, not the cause. Do not change it.

6. **Pipeline.** `bin/remind.sh:11` runs `lib/import.sh "$@" | lib/schedule.sh`. `lib/schedule.sh:6-10` splits the line at the first space and calls `valid_iso`, so invalid lines are dropped and valid ones print as `REMIND <date> <text>`. Nothing else reformats dates.

7. **Non-calendar path unaffected.** `--iso` mode (`bin/remind.sh:7-9`) skips `import.sh` entirely. The earlier `personal.txt` runs in `logs/remind.log:1-14` used `--iso`, so a fix in `import.sh` cannot change them.

## Hypotheses

- **H1 (main, strong evidence):** swapping `d[1]` and `d[2]` in `lib/import.sh:11` causes all the symptoms. Test: after the change, run `sh bin/remind.sh imports/team-december.csv` and expect six `REMIND 2026-12-DD ...` lines with 0 errors. Expected output:
  - `2026-12-02 Sprint planning`
  - `2026-12-04 Dentist`
  - `2026-12-09 Quarterly review`
  - `2026-12-15 Office party`
  - `2026-12-24 Send gifts`
  - `2026-12-31 Year-end backups`
- **H2 (minor, not seen in the data):** `import.sh` does not validate the parsed values, so a malformed date such as `2/13/2026` (month 13) would still be rejected later by `valid_iso`. That is acceptable. Do not add validation in `import.sh` unless needed.

## Open questions

- Whether the calendar export is always DD/MM/YYYY. The README says so, and the log's rejections of `15/12`, `24/12` and `31/12` only make sense if the first field is the day. If some exports use MM/DD, the input format would need to be detected per file. Nothing in the repo suggests that.
- Whether any `.csv` file in `imports/` other than `team-december.csv` depends on the current order. Only `team-december.csv` exists in that folder now.

## Where to look first

1. `lib/import.sh:11`. This is the only line that needs to change: reorder the arguments to `d[3], d[2], d[1]`.
2. `logs/remind.log:15-23`. Shows the switch-on and every symptom.
3. `README.md:8-9`. Confirms the export is day-first.

## Not examined

- `.git` history. The repo has one commit (`b13d9a5 task t3_elsewhere`), so there is no earlier version of `import.sh` to compare against.
- Tests. The repo has no test directory or script, so I did not check for one.
- I did not run the scripts. The shell commands I could run are restricted, and the log output plus a reading of the `printf` argument order is enough to confirm H1. The next agent should run the expected-output test in H1 after the fix.
- Line endings in the CSV. The file has no visible `\r`, but I did not check bytes. The `%04d`/`%02d` conversion would hide a trailing `\r` in the year anyway.
