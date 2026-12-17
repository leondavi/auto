# Findings: team calendar export reminders

**Summary:** The root cause is in the calendar-import step. `lib/import.sh` swaps the day and month when it converts the export's `DD/MM/YYYY` dates to ISO `YYYY-MM-DD`. Dates whose day is 13 or later are rejected as invalid months, and dates whose day is 12 or less come out as wrong but valid-looking dates (month and day swapped). The `--iso` path and `lib/dates.sh` are not the problem.

## Observations

1. **The swap is in the awk printf (most important).** `lib/import.sh:7` splits the date into `d[1]` (day), `d[2]` (month), `d[3]` (year), but `lib/import.sh:11` writes them in the order year, `d[1]`, `d[2]`:
   ```
   printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text
   ```
   Position 2 of the output (month) gets the day, and position 3 (day) gets the month. The file header (`lib/import.sh:2-3`) and `README.md:8-9` both say the export is day/month/year, so the code contradicts its own documentation. The correct order is `d[3], d[2], d[1]`.

2. **The log matches the swap exactly.** `logs/remind.log:17-22`:
   ```
   REMIND 2026-02-12 Sprint planning
   REMIND 2026-04-12 Dentist
   REMIND 2026-09-12 Quarterly review
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
   Source `imports/team-december.csv:2-7`:
   ```
   2/12/2026,Sprint planning      -> should be 2026-12-02
   4/12/2026,Dentist              -> should be 2026-12-04
   9/12/2026,Quarterly review     -> should be 2026-12-09
   15/12/2026,Office party        -> should be 2026-12-15 (rejected today)
   24/12/2026,Send gifts          -> should be 2026-12-24 (rejected today)
   31/12/2026,Year-end backups    -> should be 2026-12-31 (rejected today)
   ```
   So the "rejected" entries are the ones whose day is 13 or higher, and the "don't look right" entries are the ones whose day is 12 or lower. The 3 "reminders" and 3 "errors" in the log are both from this one bug. Every entry in the file is December 2026, so the month is always 12 and "month 15/24/31" is the day in the output.

3. **The validator is behaving correctly.** `lib/dates.sh:12-18` rejects month values outside 1–12 and day values outside the month's length. It receives the wrong values from import, so it reports them as invalid. Silently wrong dates such as `2026-02-12` are valid, so the validator cannot catch them. Changing `dates.sh` would not fix anything.

4. **The reminder pipeline passes dates through unchanged.** `lib/schedule.sh:6-9` takes the first field as the date and prints `REMIND <date>`, with no reordering. `bin/remind.sh:11` runs import then schedule only for non-`--iso` input. `--iso` skips import (`bin/remind.sh:9`), so personal reminders (`logs/remind.log:1-14`, the `--iso personal.txt` runs) are not affected by this bug. They do show a separate, older error (`logs/remind.log:10`, `2026-11-31`), which is a bad entry in `personal.txt`, not this bug.

5. **Text handling looks fine.** `lib/import.sh:10` removes only the first comma-delimited field, so a comma in the event text is kept. The header skip at `lib/import.sh:5` works for the `date,text` header.

## Hypotheses

- **Primary (strongly supported by the evidence above):** day and month are swapped in `lib/import.sh:11`. Test: after changing the printf to `d[3], d[2], d[1]`, run `sh bin/remind.sh imports/team-december.csv` and confirm there are 6 `REMIND 2026-12-xx` lines and no errors. Also check that `sh lib/import.sh imports/team-december.csv` prints `2026-12-02 Sprint planning` and so on.
- **Possible second issue:** the `FNR == 1 && $1 == "date"` header check (`lib/import.sh:5`) would not skip a header with a BOM or trailing whitespace, and a CRLF export would leave `\r` in the text. Not seen in this file, but worth checking if the team's real export differs from the sample.

## Open questions

- Does the real team calendar export ever write unpadded dates with a different separator (for example `-` or `.`)? `import.sh` only splits on `/`, so any other separator gives "skipped line ... no date" on stderr. The current sample uses `/` only.
- Were any reminders wrongly sent to users during December, given the swapped dates? That depends on the reminder delivery, which is not in this repo.
- The log has no entry after 2026-12-01, even though today is 2026-12-17. I could not tell whether the scheduled job has run since then.

## Where to look first

1. `lib/import.sh:11`: the printf argument order. This is the bug.
2. `lib/import.sh:2-3` and `README.md:8-9`: the documented DD/MM/YYYY format, which confirms the intended order.
3. `logs/remind.log:15-23`: the first run after the export was enabled, showing the symptoms.
4. `imports/team-december.csv`: the input sample, with 6 rows covering both the "wrong" and "rejected" cases.

## Not examined

- `.git` history: I did not check `git log -p` for when the printf line changed. The repo has one commit, so the history is unlikely to help.
- `personal.txt`: referenced by the `--iso` log runs but not present in the repo listing. I did not look for it. It is not involved in the calendar bug.
- No test files exist in the repo (none found by the file listing), so I did not run anything. I verified the bug by reading the code and matching the log lines by hand, not by running `sh bin/remind.sh`. The shell commands needed to run it were not requested, and I did not make any changes to the repository.
