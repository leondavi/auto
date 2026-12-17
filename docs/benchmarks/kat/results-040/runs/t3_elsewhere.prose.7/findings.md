# Findings: December calendar reminders

## Summary

The cause is a field-order bug in the calendar import. `lib/import.sh` reads the export's `DD/MM/YYYY` dates correctly into `d[1]`=day, `d[2]`=month, `d[3]`=year, but its `printf` emits them as year, day, month. Every December entry therefore becomes a wrong ISO date: days 1–12 come out as `2026-DD-MM` with the day and month swapped and pass validation silently, and days 13–31 come out as `2026-15-12` and similar, so they are rejected. The fix belongs in `lib/import.sh` line 11. Nothing else in the pipeline is wrong.

## Observations

1. **The argument order in the import printf is wrong** (most important). `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   The array holds day, month, year (per the README, which says the team calendar writes dates day/month/year, and per the comment at `lib/import.sh:3`). The correct order is year, month, day, i.e. `d[3], d[2], d[1]`.

2. **Reproduced.** `sh bin/remind.sh imports/team-december.csv` (run in this session, read-only) printed:
   ```
   REMIND 2026-02-12 Sprint planning
   REMIND 2026-04-12 Dentist
   REMIND 2026-09-12 Quarterly review
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
   `sh lib/import.sh imports/team-december.csv` shows the intermediate ISO lines, which are wrong:
   ```
   2026-02-12 Sprint planning
   2026-04-12 Dentist
   2026-09-12 Quarterly review
   2026-15-12 Office party
   2026-24-12 Send gifts
   2026-31-12 Year-end backups
   ```
   This matches the symptoms: the three rejected entries (15/12, 24/12, 31/12) and the three that "come out wrong" (2/12, 4/12, 9/12, which should be 2026-12-02, 2026-12-04, 2026-12-09).

3. **The log agrees.** `logs/remind.log:16-23` records the first run of `imports/team-december.csv` on 2026-12-01, with the same six lines (3 reminders, 3 errors). Lines 1–14 are earlier `--iso personal.txt` runs, which are unrelated and were fine.

4. **Downstream is correct for ISO input.** `lib/dates.sh:5-20` (`valid_iso`) and `lib/schedule.sh:4-11` correctly accept and print `YYYY-MM-DD` lines. The bad dates are only produced upstream. Nothing there needs to change.

5. **The `--iso` path does not touch import.sh.** `bin/remind.sh:7-9` runs `cat "$@" | sh lib/schedule.sh` for `--iso`, and only the calendar path goes through `lib/import.sh` (`bin/remind.sh:11`). So fixing import.sh should not affect the `--iso` reminders that already work (the log shows them running daily).

6. **Expected output after the fix** (derived by hand from the CSV, not run): the six entries should become `2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`, all valid, with no errors.

## Hypotheses

- The awk fix (`d[3], d[2], d[1]`) resolves everything in the CSV. To test: change line 11, rerun `sh bin/remind.sh imports/team-december.csv`, and expect six `REMIND 2026-12-*` lines and no `ERROR`. Also check `sh bin/remind.sh --iso` on a sample file still produces the same output as before.
- The fix should not break the header skip (`lib/import.sh:5`) or the text extraction (`lib/import.sh:9-10`), which I did not change in my reading. The text for the first six rows is unaffected by the order change.

## Open questions

- Whether the calendar export is ever in a different format (for example, US `MM/DD` or ISO) that would also need handling. The README and comment say DD/MM/YYYY, and the CSV follows it, so I assumed that is the only format.
- Whether other stored data (for example `personal.txt`, which the log refers to) has ever been produced by the import path. It is not in the repo, so I could not check it.

## Where to look first

- `lib/import.sh:11`: the `printf` argument order. This is the bug.
- `lib/import.sh:3`: the comment says the export is DD/MM/YYYY, which confirms the intended order.
- `README.md:8-10`: the team calendar writes dates day/month/year.
- `logs/remind.log:15-23`: the first failing run, for before/after comparison.

## Not examined

- Git history (`git log`/`git show`): I did not check whether import.sh changed recently. Not needed for the diagnosis.
- Edge cases I noticed but did not test: a day or month written as `00` would become an empty string after `${d#0}` in `lib/dates.sh:11` and could make the `-lt`/`-gt` tests error out. This is outside the reported problem and the CSV does not contain such a value.
- `.git` objects and `imports/` other than `team-december.csv` (there is none).
- I did not change any repository file. The only file I created is this `findings.md`.
