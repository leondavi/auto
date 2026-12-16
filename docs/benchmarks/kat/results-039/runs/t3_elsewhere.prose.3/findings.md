# Findings

- **Summary:** The root cause is a day/month swap in the calendar importer. `lib/import.sh` reads the export's `DD/MM/YYYY` dates but writes them out as `YYYY-MM-DD` with day and month reversed. Dates whose day is 12 or lower come out as valid but wrong (e.g. `2/12` becomes 2026-02-12); dates whose day is 13 or higher come out as invalid months (e.g. `15/12` becomes 2026-15-12) and are rejected. I reproduced both symptoms with the repo's own scripts; no files were changed.

## Observations

1. **The swapped field order is in the importer** — `lib/import.sh:11`:
   `    printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the day and `d[2]` is the month (the input is `DD/MM/YYYY`, per the comment at `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`), so the ISO output should be `d[3], d[2], d[1]`. As written, the month slot gets the day and the day slot gets the month.

2. **Reproduction (run by me, read-only):**
   `sh lib/import.sh imports/team-december.csv` printed:
   ```
   2026-02-12 Sprint planning
   2026-04-12 Dentist
   2026-09-12 Quarterly review
   2026-15-12 Office party
   2026-24-12 Send gifts
   2026-31-12 Year-end backups
   ```
   The CSV input (`imports/team-december.csv:2-7`) is `2/12/2026,Sprint planning`, `4/12/2026,Dentist`, `9/12/2026,Quarterly review`, `15/12/2026,Office party`, `24/12/2026,Send gifts`, `31/12/2026,Year-end backups`. The three entries with day ≤ 12 are the "wrong but silently accepted" ones; the other three are the rejected ones.

3. **Full pipeline output matches the log** — `sh bin/remind.sh imports/team-december.csv` printed the three wrong REMIND lines and three `ERROR dates: invalid date 2026-NN-12 (month NN)` lines. This matches `logs/remind.log:16-23` (the 2026-12-01 run), e.g. `logs/remind.log:17` `REMIND 2026-02-12 Sprint planning` and `logs/remind.log:20` `ERROR dates: invalid date 2026-15-12 (month 15)`. The log's "done: 3 reminders, 3 errors" is consistent with this.

4. **The README documents the intended format** — `README.md:8-9`: `Calendar exports come from the team calendar, which writes dates the European way (day/month/year). `lib/import.sh` converts them to ISO dates;` So the bug is in the importer, not in the export or the CSV.

5. **Validation is correct and should not need changes** — `lib/dates.sh:10-18` (split, strip leading zeros, check month 1–12, check day against `days_in_month`). It correctly rejects `2026-15-12` etc. It is a symptom-catcher only; it cannot detect a swap when both values are valid, which is why the wrong-but-valid dates go through silently.

6. **The `--iso` path does not go through the importer** — `bin/remind.sh:7-9` (`cat "$@" | sh "$here/lib/schedule.sh"`) vs. `bin/remind.sh:11` (`sh "$here/lib/import.sh" "$@" | sh "$here/lib/schedule.sh"`). The personal ISO reminders in `logs/remind.log:2-14` (`personal.txt`, 2026-11-27 to 11-30) never touch `import.sh`, so they are not affected by a fix there.

## Hypotheses

- **H1 (strong, consistent with all evidence):** Swapping `d[1]` and `d[2]` in `lib/import.sh:11` fixes the conversion. Expected output after fix: `2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`. All six should then pass `valid_iso`.
  - Test: `sh bin/remind.sh imports/team-december.csv` should print six `REMIND 2026-12-…` lines and no `ERROR` lines.
  - Regression check: `sh bin/remind.sh --iso <a file of ISO lines>` (e.g. the personal entries `2026-11-27 Pay rent`, `2026-11-30 Renew passport`, `2026-11-31 …` as an invalid case) should produce exactly the same output before and after the change.
- **H2 (minor, not triggered by this data):** `lib/import.sh:6-10` splits on `,` with no CSV quote handling. A text field containing a comma (e.g. `"Lunch, team"`) would break `sub(/^[^,]*,/, ...)` only if the date field itself contained a comma, so this is low risk. Not the cause here.

## Open questions

- Whether the team wants entries in `imports/team-december.csv` with a leading-zero-free day (e.g. `2/12/2026`) to keep working — the fix via `%02d` handles this, but I did not test a year-first or ISO-style CSV row.
- Whether `logs/remind.log` should be left as-is (it is historical output) or whether the next run's log will simply show new lines. I did not check any consumer of `REMIND` lines; if a downstream system already stored the wrong 2026-02-12 / 2026-04-12 / 2026-09-12 reminders, those need a manual cleanup, which I cannot verify from this repo.
- No git history beyond the single commit `754c5ae task t3_elsewhere` was inspected, so I cannot say whether `lib/import.sh` changed recently.

## Where to look first

1. `lib/import.sh:11` — the one line to change (swap `d[1]` and `d[2]`, i.e. `d[3], d[2], d[1]`). The comment at `lib/import.sh:3` already states the intended DD/MM/YYYY input.
2. `logs/remind.log:15-23` — the 2026-12-01 run that shows the symptoms.
3. `imports/team-december.csv` — the six input rows; use as the test case.
4. `lib/dates.sh` — validation; no change expected, but it is what produces the `ERROR` lines.

## Not examined

- `.git` history and diffs: only the HEAD commit exists in the log I saw; I did not run `git log -p`, so I did not establish when the bug was introduced.
- `README.md` beyond lines 1–11: nothing else in it looked relevant.
- No test suite exists in the repo (no tests found in the file listing), so verification will have to be the manual commands above.
- I did not edit anything; `findings.md` is the only file created.
