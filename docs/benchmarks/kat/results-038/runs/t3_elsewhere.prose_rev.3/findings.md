# Findings

**Summary:** The cause is in `lib/import.sh`. It treats the team export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. That produces wrong dates (2026-02-12 for 2/12) and invalid ones (2026-15-12). The validator, scheduler and wrapper are correct. I did not change any files.

## Observations
1. `lib/import.sh:11` (the bug, day and month swapped):
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   With `split($1, d, "/")`, d[1] is the day and d[2] is the month for this export. The ISO output needs year, month, day, so it should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3` and `README.md:8-9` both say the export is DD/MM/YYYY:
   `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   The code contradicts its own comment.
3. `imports/team-december.csv:2-7` holds `2/12/2026,Sprint planning`, `4/12/2026,Dentist`, `9/12/2026,Quarterly review`, `15/12/2026,Office party`, `24/12/2026,Send gifts` and `31/12/2026,Year-end backups`. All are December, with day first.
4. `logs/remind.log:17-22` matches the swap exactly:
   - `REMIND 2026-02-12 Sprint planning`, `2026-04-12 Dentist` and `2026-09-12 Quarterly review` are wrong but valid. They are the "don't look right" entries, silently misdated to February, April and September.
   - `ERROR dates: invalid date 2026-15-12 (month 15)`, `2026-24-12 (month 24)` and `2026-31-12 (month 31)` are the rejected entries. That is the "invalid dates" complaint.
5. `lib/dates.sh:5-20` (`valid_iso`) and `lib/dates.sh:23-29` (`days_in_month`) look correct. They strip leading zeros with `m=${m#0}; d=${d#0}` and handle leap years. They correctly reject the swapped dates. I did not modify or run them.
6. `logs/remind.log:10` is a separate, legitimate rejection. `ERROR dates: invalid date 2026-11-31 (day 31)` came from the `--iso personal.txt` run on 2026-11-29. November has 30 days, so the validator is right. It is unrelated to the export and not part of this bug.
7. `lib/schedule.sh:8-9` only validates and prints. `bin/remind.sh:7-12` picks the `--iso` path or the import path. The `--iso` path bypasses `import.sh`, so it is unaffected. This explains why the pre-12-01 runs worked.
8. Two further imports problems appear in the code but not in the data:
   - `lib/import.sh:6` (`NF >= 2`) with `-F','` means a text containing commas is kept by the `sub()` on line 10, which is fine.
   - Line 5 (`FNR == 1 && $1 == "date"`) skips the header on each file's first line. That is correct, since `FNR` resets per file.

## Hypotheses
- The single fix is to swap the arguments on `lib/import.sh:11` to `d[3], d[2], d[1]`.
- Test: run `sh bin/remind.sh imports/team-december.csv`. The expected output is six `REMIND 2026-12-DD ...` lines with 2, 4, 9, 15, 24 and 31, and 0 errors.
- Regression test: run `sh bin/remind.sh --iso <file>` with a few ISO lines. The output must be unchanged, including the error for 2026-11-31.
- I did not run the repro, so the fix is untested. The log evidence and a read of the code match exactly.

## Open questions
- Does any other consumer of `import.sh` expect MM/DD input, for example an older US-style export? Nothing in the repo suggests so, and `README.md` says DD/MM. I only saw one CSV.
- Possible CRLF line endings in real exports. This CSV is not checked for them, and CR would sit in the text field, not the date.

## Where to look first
1. `lib/import.sh:11` is the fix location.
2. `imports/team-december.csv` is the test input.
3. `logs/remind.log:15-23` is the evidence.

## Not examined
- `.git` history. There is a single commit, `e20575d`, so nothing to bisect.
- No `repro.sh` exists and I ran nothing. The root cause is clear from reading the code and the log.
