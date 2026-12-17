# Findings

**Summary:** Cause found and reproduced. `lib/import.sh` mixes up day and month when it turns the DD/MM/YYYY export into ISO dates. The fix belongs in `lib/import.sh:11` only. `lib/dates.sh` and `lib/schedule.sh` work correctly and should not be changed.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` — after `split($1, d, "/")`, d[1]=day and d[2]=month (the comment at `lib/import.sh:3` says "The export writes dates as DD/MM/YYYY"). So it prints YYYY-DD-MM. It should be `d[3], d[2], d[1]`.
2. I reproduced it with `sh bin/remind.sh imports/team-december.csv`:
   ```
   REMIND 2026-02-12 Sprint planning      (should be 2026-12-02)
   REMIND 2026-04-12 Dentist              (should be 2026-12-04)
   REMIND 2026-09-12 Quarterly review     (should be 2026-12-09)
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
   This matches `logs/remind.log`. Days 13 and higher get rejected, and days 1–12 come out with the wrong date ("don't look right").
3. `logs/remind.log` — `2026-11-29T07:00:01Z ERROR dates: invalid date 2026-11-31 (day 31)` comes from the `--iso personal.txt` path, before the export was switched on. `dates.sh` is right to reject it: it is bad data, not this bug. Do not "fix" the validator.
4. The `--iso` path (`bin/remind.sh:9`) skips import.sh, so changing import.sh cannot affect it.

## Hypotheses
None open. The cause is proven by the repro.

## Open questions
- Does `personal.txt` really contain 2026-11-31? It is not in the repo, so I could not check.

## Where to look first
- `lib/import.sh:11`: swap to `d[3], d[2], d[1]`. Then run `sh bin/remind.sh imports/team-december.csv` and expect six REMIND lines dated 2026-12-02 … 2026-12-31 with no errors.

## Not examined
- I only checked `dates.sh` by reading it. Its leap-year logic and the `${m#0}` handling look fine.
