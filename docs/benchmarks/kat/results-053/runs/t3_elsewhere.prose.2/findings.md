# Findings: broken December reminders after team calendar export

**Summary:** The root cause is in the calendar importer, `lib/import.sh`. It reads the export's `DD/MM/YYYY` dates with the day and month fields swapped, so it emits `YYYY-DD-MM`. Days above 12 then fail validation (rejected), and days 1–12 pass validation but land in the wrong month (e.g. 2/12/2026 becomes 2026-02-12). The fix belongs in `lib/import.sh`, not in `lib/dates.sh` or `lib/schedule.sh`, which behave correctly.

## Observations

1. **The swap is in the awk printf (most important).** `lib/import.sh:7` splits the date on `/`, so `d[1]` = day, `d[2]` = month, `d[3]` = year. `lib/import.sh:11` then prints them as year, month, day:
   ```
   printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text
   ```
   That puts the day in the month slot and the month in the day slot. The README (`README.md:8-9`) says the export is day/month/year, so the mapping should be `d[3], d[2], d[1]`.

2. **Logged errors match the swap exactly.** `logs/remind.log:20-22`:
   ```
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
   These are the source rows `15/12/2026`, `24/12/2026`, `31/12/2026` (`imports/team-december.csv:5,6,7`).

3. **Wrong-but-accepted dates.** `logs/remind.log:17-19`:
   ```
   REMIND 2026-02-12 Sprint planning
   REMIND 2026-04-12 Dentist
   REMIND 2026-09-12 Quarterly review
   ```
   The sources are `2/12/2026`, `4/12/2026`, `9/12/2026` (`imports/team-december.csv:2-4`). Correct output is 2026-12-02, 2026-12-04, 2026-12-09.

4. **Expected corrected output** (for the fixer to check against): `2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`. All six rows in the CSV should produce a reminder.

5. **Validation is correct.** `lib/dates.sh:5-20` (`valid_iso`) checks month 1–12, then day against `days_in_month` (`lib/dates.sh:23-29`). It rejects the invalid dates correctly. It is not the bug, but it is what surfaces the bad input.

6. **Pipeline.** `bin/remind.sh:11` runs `import.sh "$@" | schedule.sh` for CSV input. `lib/schedule.sh:8-10` validates each line and prints `REMIND`. The `--iso` path (`bin/remind.sh:9`) skips import entirely, so a fix to `import.sh` does not affect `--iso` users.

7. **Unrelated log noise.** `logs/remind.log:10` shows `ERROR dates: invalid date 2026-11-31 (day 31)` from an earlier `personal.txt` run (2026-11-29). This is a November entry in a file that is not in the repo. It is not part of this bug, but a fix that changes `dates.sh` could mask or alter it. Leave it alone.

## Hypotheses

- **H1 (strong, consistent with all evidence):** the day/month index swap in `lib/import.sh:11`. Test: after changing to `d[3], d[2], d[1]`, run `sh bin/remind.sh imports/team-december.csv`. Expect six REMIND lines dated 2026-12-02, 12-04, 12-09, 12-15, 12-24, 12-31 and zero ERRORs. Also run `sh bin/remind.sh --iso` on a sample file to confirm that path is unchanged.
- **H2 (not supported):** zero-padding. The `%02d` format already handles missing leading zeros, and the rows that failed had two-digit days and months.

## Open questions

- Was `imports/team-december.csv` ever exported in the other order, or is the team's export format guaranteed to be DD/MM/YYYY? The README says day/month/year, so I assumed that.
- `personal.txt` is referenced in `logs/remind.log` but is not in the repo. I could not check its contents.
- The log has no entries after 2026-12-01, so I could not tell whether the broken output was ever acted on.

## Where to look first

1. `lib/import.sh:11`: the printf argument order. This is the fix.
2. `lib/import.sh:7`: the split that assigns `d[1]`=day, `d[2]`=month. Confirm the mapping while editing.
3. `imports/team-december.csv`: the six test rows.
4. `logs/remind.log:15-23`: the failing run, for before/after comparison.

## Not examined

- `.git` history: the repo has one commit (`40e3d7d task t3_elsewhere`), so there is no earlier version to diff against.
- Quoted CSV fields or commas inside the text column. None appear in the export, but `import.sh` uses a plain `-F','` split and `sub(/^[^,]*,/, ...)`, so a quoted date field would not parse. Not triggered by current data.
- An edge case in `lib/dates.sh:10-11`: a month or day of `00` would give an empty string after `${m#0}`, and `[ "" -lt 1 ]` would produce a shell test error rather than a clean rejection. Not in the data; I did not change or test it.
- I did not run the scripts. The investigation is from reading the code and comparing the log against the CSV.
