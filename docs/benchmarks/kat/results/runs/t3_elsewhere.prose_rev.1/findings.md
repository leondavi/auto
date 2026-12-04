# Findings

- **Summary:** The CSV importer treats the team export's DD/MM/YYYY dates as MM/DD/YYYY (swapped day and month). That causes both symptoms. The fix belongs in `lib/import.sh`. `lib/dates.sh` and `lib/schedule.sh` behave correctly.

## Observations
1. `lib/import.sh:12`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   It prints d[1] (the day) in the month slot and d[2] (the month) in the day slot. The header comment at `lib/import.sh:2-3` and the README both say the export is DD/MM/YYYY, so the code contradicts its own documentation.
2. `imports/team-december.csv` is all December: `2/12/2026,Sprint planning`, `4/12/2026,Dentist`, `9/12/2026,Quarterly review`, `15/12/2026,Office party`, `24/12/2026,Send gifts`, `31/12/2026,Year-end backups`.
3. `logs/remind.log`, run of 2026-12-01:
   - Days 2, 4 and 9 come out as the wrong month: `REMIND 2026-02-12 Sprint planning`, `REMIND 2026-04-12 Dentist`, `REMIND 2026-09-12 Quarterly review`. These are valid ISO dates but wrong, so the output "doesn't look right" without any error.
   - Days 15, 24 and 31 are rejected: `ERROR dates: invalid date 2026-15-12 (month 15)`, and likewise for 24 and 31. The `valid_iso` month check (`lib/dates.sh:11`) correctly rejects them.
4. `lib/dates.sh` and `lib/schedule.sh` are correct. `valid_iso` takes ISO input and strips leading zeros, and `printf %02d` pads again. Don't change them.
5. Unaffected path: `bin/remind.sh --iso personal.txt` skips import.sh entirely. The Nov log entries are fine. The 2026-11-29 error `invalid date 2026-11-31 (day 31)` is a genuinely invalid date in personal.txt, which is not in the repo. It is not related to this bug.
6. `bin/remind.sh:9-12`: the non-`--iso` branch pipes `import.sh` into `schedule.sh`, so import.sh is the only place that converts the format.

## Hypotheses
Proven by reading the code and the log. The fix is to swap the arguments: `d[3], d[2], d[1]`. To test, run `sh bin/remind.sh imports/team-december.csv`. The expected output is six REMIND lines, `2026-12-02` through `2026-12-31`, with no errors. I did not run it. The repro command isn't in the allowed list, though `sh bin/*` is, so it should work.

## Open questions
- Whether other exports exist that use a different order. The README says the team calendar is always DD/MM/YYYY.
- `personal.txt` isn't in the repo, so I can't verify the Nov-31 entry.
- Whether to harden import.sh further, for example by skipping a date that fails validation or by handling 2-digit years. This is not needed for the reported bug.

## Where to look first
`lib/import.sh:12`, the one-line swap. Keep `%02d` padding, since the input has no leading zeros. Then rerun against `imports/team-december.csv` and with `--iso` to confirm nothing else changes.

## Not examined
Git history (only one commit), and quoted CSV fields containing commas. The text handling at `lib/import.sh:10` keeps everything after the first comma, which looks fine.
