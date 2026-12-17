# Findings

- **Summary:** The team calendar CSV is `DD/MM/YYYY`, but `lib/import.sh` swaps day and month when it builds the ISO date. Every entry whose day is 12 or lower comes out with the wrong month (e.g. `2/12/2026` becomes 2026-02-12), and entries whose day is above 12 become invalid "month" values (e.g. `15/12/2026` becomes 2026-15-12) and are dropped by `lib/dates.sh`. The fix belongs in `lib/import.sh`, line 11. The ISO path (`--iso`) and the validator look correct.

## Observations

1. **The bug is the field order in the printf call.** `lib/import.sh:7` splits `$1` on `/` into `d[1]`=day, `d[2]`=month, `d[3]`=year (the header comment on line 3 confirms DD/MM/YYYY). Line 11 then prints them in the wrong order:
   `lib/import.sh:11`: `    printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   It prints year, then day, then month. ISO needs year, month, day, which is `d[3], d[2], d[1]`.

2. **The run log shows the symptoms.** `logs/remind.log` (lines 15–23) is the first run with the team export, on 2026-12-01:
   - `logs/remind.log:17`: `... REMIND 2026-02-12 Sprint planning` (source `2/12/2026`, should be 2026-12-02)
   - `logs/remind.log:18`: `... REMIND 2026-04-12 Dentist` (source `4/12/2026`, should be 2026-12-04)
   - `logs/remind.log:19`: `... REMIND 2026-09-12 Quarterly review` (source `9/12/2026`, should be 2026-12-09)
   - `logs/remind.log:20`: `... ERROR dates: invalid date 2026-15-12 (month 15)` (source `15/12/2026`)
   - `logs/remind.log:21`: `... ERROR dates: invalid date 2026-24-12 (month 24)` (source `24/12/2026`)
   - `logs/remind.log:22`: `... ERROR dates: invalid date 2026-31-12 (month 31)` (source `31/12/2026`)
   - `logs/remind.log:23`: `... done: 3 reminders, 3 errors`

   The source is `imports/team-december.csv` (lines 2–7). The three entries with day ≤ 12 come out as wrong-month reminders, and the three with day > 12 are rejected. This matches the report exactly.

3. **The validator rejects the swapped output as designed.** `lib/dates.sh:12-14` checks month 1–12 and reports `(month N)`, which is why the errors say "month 15/24/31". `lib/dates.sh:16-18` checks the day against `days_in_month`. The validator does its job; the input it receives is wrong.

4. **The other path is intact.** `bin/remind.sh:7-9` sends `--iso` input straight to `lib/schedule.sh`, skipping `import.sh`. Existing ISO users (`personal.txt`, per `logs/remind.log:1–14`) should not be affected by a change to `import.sh`. Their earlier runs show correct output, including the rejection of `2026-11-31` on `logs/remind.log:10`.

5. **Nothing to fix in the reminder path.** `lib/schedule.sh:4-10` only validates and prints. It does no date conversion.

## Hypotheses

- **Main hypothesis (strong, matches all log lines):** swapping `d[1]` and `d[2]` in `lib/import.sh:11` is the whole cause. Test: run `sh bin/remind.sh imports/team-december.csv` after the fix. Expected output: `REMIND 2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`, with no errors. Also run `sh bin/remind.sh --iso personal.txt` (or any ISO file) and confirm the output is unchanged.
- **Minor, not seen yet:** `lib/import.sh` does not trim whitespace or `\r` from `d[3]`. If the export uses CRLF or spaces after commas, `%04d` would still work, but `valid_iso` could fail on a trailing `\r`. The sample CSV has no such characters, so this is unconfirmed.

## Open questions

- Whether the calendar export ever uses ISO or `MM/DD` dates. The README (`README.md:8-10`) says DD/MM/YYYY, and the log's ISO runs are a separate source, so this is probably not an issue, but the file doesn't say so.
- Whether any text field contains a comma. `import.sh` strips only the first field (line 10), so text with commas would still come through intact. The CSV has none.
- Whether `logs/remind.log` entries for Nov 27–30 (`personal.txt`) were produced by the same code. They are `--iso` runs, so they are not affected by `import.sh`.

## Where to look first

- `lib/import.sh:11`: the printf argument order. This is the fix.
- `lib/import.sh:3`: the comment that states the DD/MM/YYYY format. Keep this as the reference.
- `logs/remind.log:15–23`: evidence of the bug, and the expected output after the fix.
- `imports/team-december.csv`: the six December entries used to verify the fix.

## Not examined

- **git history:** There is only one commit (`d624ac1 task t3_elsewhere`), so there is no earlier version to compare against. I did not check whether `import.sh` was changed at some point.
- **`personal.txt`:** This file is referred to in the log but is not in the repo. I did not examine it.
- **Tests:** No test files exist in the repo (the file listing shows none). I did not run anything, because the task was investigation only.
- **Other `.csv` files:** The repo has one export. `bin/remind.sh` accepts several, so any others would have the same problem.
