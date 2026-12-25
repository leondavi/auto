# Findings

## Summary

The December calendar import converts `DD/MM/YYYY` into ISO dates with the day and month swapped. The bug is in `lib/import.sh:11`. Entries whose day is 12 or less come out as valid but wrong dates (e.g. `2/12/2026` becomes `2026-02-12`), and entries whose day is 13 or more fail validation as "month 15/24/31". The fix belongs in `lib/import.sh`, not in `lib/dates.sh` or `lib/schedule.sh`, which are behaving correctly.

## Observations

1. **The printf argument order is wrong.** `lib/import.sh:11`:
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `split($1, d, "/")` gives `d[1]`=day, `d[2]`=month, `d[3]`=year (the export is DD/MM/YYYY, per `lib/import.sh:3`, `README.md:8`). The format emits year, then `d[1]` (day) in the month slot, then `d[2]` (month) in the day slot. Output is YYYY-DD-MM. The correct order is `d[3], d[2], d[1]`.

2. **The log shows the symptom exactly.** `logs/remind.log:17-22` (run at 2026-12-01T07:00:01Z):
   - `REMIND 2026-02-12 Sprint planning`. Source `2/12/2026`, which should be 2026-12-02.
   - `REMIND 2026-04-12 Dentist`. Source `4/12/2026`, should be 2026-12-04.
   - `REMIND 2026-09-12 Quarterly review`. Source `9/12/2026`, should be 2026-12-09.
   - `ERROR dates: invalid date 2026-15-12 (month 15)`. Source `15/12/2026`, should be 2026-12-15.
   - `ERROR dates: invalid date 2026-24-12 (month 24)`. Source `24/12/2026`, should be 2026-12-24.
   - `ERROR dates: invalid date 2026-31-12 (month 31)`. Source `31/12/2026`, should be 2026-12-31.
   - `done: 3 reminders, 3 errors`.

3. **The source data is clean.** `imports/team-december.csv:1-7` has a `date,text` header and six rows, all `D/M/2026` with no leading zeros, in the form the importer expects. The file has no CR characters (a Grep for `\r` found none).

4. **The validator is correct and is not the problem.** `lib/dates.sh:12-18` rejects month > 12 and day > days-in-month. It is doing its job by rejecting `2026-15-12` and the like. It also handles leading zeros (`m=${m#0}`, `d=${d#0}`), so it is fine once given a correct ISO date.

5. **The `--iso` path does not use the importer.** `bin/remind.sh:7-9` sends `--iso` input straight to `lib/schedule.sh`, bypassing `lib/import.sh`. `logs/remind.log:1-14` shows `personal.txt` runs from before the export was switched on, all producing correct output. A fix in `lib/import.sh` should not affect them.

6. **The schedule step passes dates through unchanged.** `lib/schedule.sh:6-9` splits off the first field and prints `REMIND <date> <text>` if it validates. There is nothing to fix there.

7. **The log is a record of the broken run.** `logs/remind.log` is append-only history. Do not edit it. A re-run after the fix should append new lines.

## Hypotheses

- **H1 (main, strong):** Swapping `d[1]` and `d[2]` at `lib/import.sh:11` fixes both symptoms. Test: run `sh bin/remind.sh imports/team-december.csv` before and after the change. Expected after the fix: `REMIND 2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`, and zero errors. Also run `sh bin/remind.sh --iso personal.txt`, if that file is available, and confirm output is unchanged. No such file is in the repo, so construct a small one with the same lines as `logs/remind.log:2-3` (`2026-11-27 Pay rent`, `2026-11-30 Renew passport`) to check.
- **H2 (minor):** Text containing commas. `lib/import.sh:9-10` keeps everything after the first comma, so this should be fine. Not tested. Could be checked with a row like `5/12/2026,Lunch, team`.

## Open questions

- Is `imports/team-december.csv` the only export, or will future files use the same format? The fix is the same either way, since the README says all exports are DD/MM/YYYY.
- Whether the team calendar ever emits ISO or US-format dates. Nothing in the repo suggests this. The README (`README.md:8`) says European order.
- Whether anyone already acted on the wrong reminders (e.g. `2026-02-12`, `2026-04-12`, `2026-09-12`, dates in the past relative to 2026-12-01). That is an operational question, not a code question.

## Where to look first

1. `lib/import.sh:11`: the printf argument order. This is the fix.
2. `logs/remind.log:15-23`: the failing run, for the expected-vs-actual comparison.
3. `lib/dates.sh:5-20`: the validator. Read-only; no change needed.
4. `bin/remind.sh:7-12`: the two code paths. Confirms `--iso` is separate.

## Not examined

- **git history.** Attempting `git -C ... ls-files` required approval and was refused, so I did not see `git log` or `git diff` for `lib/import.sh`. I cannot say whether the swap was introduced in a recent commit (the single commit is `6ed3b59 task t3_elsewhere`). Not needed for the fix, but useful for context.
- **Running the scripts.** I could not run `sh bin/remind.sh` in this session (only read and search were used), so the expected output above comes from reading the code, not from a run. The next agent should run it to confirm.
- **Other files in `imports/` and `logs/`.** Only one CSV and one log exist, and both were read in full.
- **`.git` objects.** Not read.
