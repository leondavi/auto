# Findings

## Summary

The bug is in the calendar-export converter `lib/import.sh`. It reads the European `DD/MM/YYYY` dates from `imports/team-december.csv` but emits them as `YYYY-MM-DD` with the day and month fields swapped. That produces the wrong dates for days 1–12 (e.g. `2/12/2026` becomes `2026-02-12`) and invalid "month" values for days 13–31 (e.g. `15/12/2026` becomes `2026-15-12`, which `dates.sh` rejects). The ISO path (`--iso`, used by `personal.txt`) does not go through `import.sh` and is not affected by this bug.

## Observations

1. **Swapped fields in the converter (root cause).** `lib/import.sh:7` splits the first CSV column on `/`, so `d[1]` = day, `d[2]` = month, `d[3]` = year:
   ```
   n = split($1, d, "/")
   ```
   `lib/import.sh:11` then prints them in the order year, month, day, i.e. `d[3], d[1], d[2]`:
   ```
   printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text
   ```
   That order is only right if the input were `MM/DD/YYYY`. The file's own header comment says the input is `DD/MM/YYYY` (`lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`), and `README.md:8` says the same. The correct order would be `d[3], d[2], d[1]`.

2. **Input data** (`imports/team-december.csv:2-7`), all in `DD/MM/YYYY`:
   ```
   2/12/2026,Sprint planning
   4/12/2026,Dentist
   9/12/2026,Quarterly review
   15/12/2026,Office party
   24/12/2026,Send gifts
   31/12/2026,Year-end backups
   ```

3. **Log confirms the swap and the rejections** (`logs/remind.log:16-23`, last run on 2026-12-01):
   ```
   2026-12-01T07:00:01Z run: sh bin/remind.sh imports/team-december.csv
   2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning
   2026-12-01T07:00:01Z REMIND 2026-04-12 Dentist
   2026-12-01T07:00:01Z REMIND 2026-09-12 Quarterly review
   2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)
   2026-12-01T07:00:01Z ERROR dates: invalid date 2026-24-12 (month 24)
   2026-12-01T07:00:01Z ERROR dates: invalid date 2026-31-12 (month 31)
   2026-12-01T07:00:02Z done: 3 reminders, 3 errors
   ```
   Expected correct output: `2026-12-02`, `2026-12-04`, `2026-12-09`, `2026-12-15`, `2026-12-24`, `2026-12-31` (six reminders, zero errors). The three "rejected" entries are the 13th–31st ones (15, 24, 31), which are only rejected because the month is taken from the day field. The three "wrong-looking" ones are the 1st–12th ones.

4. **Pipeline wiring** (`bin/remind.sh:11`): `sh "$here/lib/import.sh" "$@" | sh "$here/lib/schedule.sh"`. Only the CSV path goes through `import.sh`; `--iso` (`bin/remind.sh:9`) pipes straight to `schedule.sh`. So a fix in `import.sh` alone leaves the ISO path untouched.

5. **Validator is behaving correctly** (`lib/dates.sh:12-18`). It rejects month 15/24/31 as it should. The validator is not the bug; it only exposes the bad input from the converter.

6. **Existing working behaviour to preserve** (`logs/remind.log:1-14`): the `--iso personal.txt` runs produced correct `REMIND` lines and correctly reported `ERROR dates: invalid date 2026-11-31 (day 31)` on 2026-11-29. The fix must not change `valid_iso`, `schedule.sh`, or the ISO path.

## Hypotheses

- **H1 (most likely, strongly supported):** Swapping `d[1]` and `d[2]` in the `printf` at `lib/import.sh:11` is the whole cause. Test: after the fix, run `sh bin/remind.sh imports/team-december.csv` and expect six `REMIND 2026-12-xx` lines and no `ERROR` lines. Also run `sh bin/remind.sh --iso personal.txt`-equivalent input (any existing ISO file) and confirm output is unchanged.
- **H2 (unlikely, not seen in data):** CRLF line endings or stray whitespace could leave `\r` in `$1`/`text`. I did not check for this (see Not examined). If present, dates could fail to match even after the swap fix.

## Open questions

- Is there an intended reference output or expected-reminder file anywhere? None exists in the repo; the expected results above are derived from the README's stated `DD/MM/YYYY` format, not from a reference.
- Should dates in `MM/DD/YYYY` ever be accepted? The README and the code comment both say DD/MM, so this was assumed not to be needed.

## Where to look first

1. `lib/import.sh:11` — the `printf` argument order is the fix (`d[3], d[2], d[1]`). Possibly also update the comment at `lib/import.sh:3` only if wording needs it (it is already correct).
2. `lib/import.sh:7-8` — the split and the 3-part check; no change expected.
3. `logs/remind.log:16-23` — the evidence for the expected before/after.

## Not examined

- **No tests exist** in the repo (none in the file listing), so there is no automated check for the converter; verification has to be by running the script.
- **Git history:** only one commit (`6ebe018 task t3_elsewhere`) is present, so I could not see whether `import.sh` ever worked differently. I did not run `git log` / `git blame` on it.
- **Raw bytes of the CSV:** I read it as text but did not check for CRLF, BOM, or trailing spaces (`imports/team-december.csv`).
- **`lib/schedule.sh` details** beyond reading it: it is a simple read loop and I judged it correct for the valid input; I did not run it.
- **Shell execution:** I did not run any script (instruction was investigate-only and the environment is headless), so the expected output above is derived by reading the code, not by execution. The log in `logs/remind.log` is the only runtime evidence.
