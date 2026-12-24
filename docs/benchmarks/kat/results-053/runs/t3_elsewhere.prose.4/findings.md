# Findings: December calendar reminders broken

## Summary
The root cause is in the CSV importer: `lib/import.sh` reads the day/month/year export (DD/MM/YYYY) but assigns the date parts in the wrong order when building the ISO date (it treats the first field as month and the second as day). Days 1–12 come out with day and month swapped (e.g. `2/12/2026` → `2026-02-12`), and days 13–31 become invalid "months" and are rejected. The validator (`lib/dates.sh`) and the ISO path (`--iso`) behave correctly. I did not change any files.

## Observations

1. **Wrong field order in the importer (primary cause)** — `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `split($1, d, "/")` puts the first field in `d[1]`, which is the day in the export (`lib/import.sh:3` says "dates as DD/MM/YYYY"). The output order is year, month=d[1], day=d[2], so it should be year=d[3], month=d[2], day=d[1].

2. **Evidence in the run log** — `logs/remind.log:17-23` (run at 2026-12-01T07:00:01Z on `imports/team-december.csv`):
   - `REMIND 2026-02-12 Sprint planning` (source `2/12/2026`, should be 2026-12-02)
   - `REMIND 2026-04-12 Dentist` (source `4/12/2026`, should be 2026-12-04)
   - `REMIND 2026-09-12 Quarterly review` (source `9/12/2026`, should be 2026-12-09)
   - `ERROR dates: invalid date 2026-15-12 (month 15)` (source `15/12/2026`, should be 2026-12-15)
   - `ERROR dates: invalid date 2026-24-12 (month 24)` (source `24/12/2026`)
   - `ERROR dates: invalid date 2026-31-12 (month 31)` (source `31/12/2026`)
   This matches the report: the rejected entries are the days > 12, and the accepted ones are wrong-looking.

3. **Input data** — `imports/team-december.csv:1-7`: header `date,text`, then six rows, all `D/12/2026` format, days 2, 4, 9, 15, 24, 31. Expected correct ISO dates: 2026-12-02, 2026-12-04, 2026-12-09, 2026-12-15, 2026-12-24, 2026-12-31. Six entries total; the log shows 3 reminders + 3 errors, consistent with the swap.

4. **Validator is correct** — `lib/dates.sh:12`: `if [ "$m" -lt 1 ] || [ "$m" -gt 12 ]; then` and `lib/dates.sh:16`: `if [ "$d" -lt 1 ] || [ "$d" -gt "$max" ]; then`. It correctly rejects the swapped values; it is not the bug. Changing it would be wrong.

5. **Documented contract** — `README.md:8-10`: "Calendar exports come from the team calendar, which writes dates the European way (day/month/year). `lib/import.sh` converts them to ISO dates". So the importer is the designated place for the conversion.

6. **Other paths that must keep working** — `bin/remind.sh:9` (`--iso` path: `cat "$@" | sh "$here/lib/schedule.sh"`) bypasses `import.sh` entirely; `logs/remind.log:1-14` shows successful earlier `--iso personal.txt` runs (Nov). A fix limited to `lib/import.sh` cannot affect them.

7. **Leading zeros** — `lib/dates.sh:11` strips leading zeros (`m=${m#0}; d=${d#0}`), and `import.sh:11` uses `%02d`, so unpadded day/month (e.g. `2/12`) are handled once the order is right. Not a separate bug, but a regression test should include unpadded inputs.

## Hypotheses
- **H1 (most likely, strongly supported):** swapped `d[1]`/`d[2]` in `lib/import.sh:11` is the whole cause of both symptoms (rejections and wrong dates). Test: after changing line 11 to `d[3], d[2], d[1]`, run `sh bin/remind.sh imports/team-december.csv` and expect six `REMIND 2026-12-xx` lines (02, 04, 09, 15, 24, 31) and zero errors. Also run `sh bin/remind.sh --iso personal.txt` (or equivalent ISO input) and confirm output is unchanged from before.
- **H2 (unlikely):** the CSV might have been exported in a different order for some rows. Nothing in the file suggests this (all rows are `D/12/2026`), so not expected.

## Open questions
- I could not confirm the intended behavior for the header-skip or for rows with fewer than 3 date parts beyond what the code does (it logs and skips them). Not needed for this bug.
- Whether the team calendar ever exports ISO or US (MM/DD) dates was not checked; the README says European, so I assumed DD/MM.

## Where to look first
1. `lib/import.sh:11` — the one line to change (field order). Also see `lib/import.sh:3` for the documented format comment.
2. `logs/remind.log:15-23` — the Dec 1 run that shows the symptoms.
3. `imports/team-december.csv` — the six input rows for a regression check.
4. `lib/dates.sh` — validator; read only to confirm it should not be changed.

## Not examined
- **git history**: my attempt to run `git log` was refused (requires approval), so I did not see prior commits or whether `import.sh` changed recently. The repo's HEAD is `13bce90 task t3_elsewhere` per the session context.
- **`logs/remind.log` beyond lines 1-23**: I only searched for the full log content with a pattern (it appeared to be ~23 lines); I did not inspect any later runs. The first 23 lines covered everything relevant.
- **`lib/schedule.sh`**: the file is named in the README as "prints the reminders" but I did not read it; the reminder lines in the log come from it, and its output format looked correct from the log (`REMIND YYYY-MM-DD text`). Worth a quick look if the fix changes the output format (it should not).
- **No tests exist** in the repo (none were listed in the file glob), so verification must be manual, as in the test commands above.
