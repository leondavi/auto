# Findings: calendar export reminders wrong and rejected

## Summary
The team calendar export is parsed with day and month swapped. `lib/import.sh` reads the export's `D/M/YYYY` dates as if they were `M/D/YYYY`, so every entry comes out with the wrong ISO date. Entries whose day is greater than 12 become invalid months (15, 24, 31) and are rejected. I reproduced this by running `sh bin/remind.sh imports/team-december.csv`, which gives the same output as `logs/remind.log` lines 17-22.

## Observations
1. **Swapped fields in the awk printf (root cause)** — `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the day and `d[2]` is the month in the export, but the format emits year, then `d[1]` as month, then `d[2]` as day. The correct order is `d[3], d[2], d[1]`.
   Evidence: the input `2/12/2026,Sprint planning` (`imports/team-december.csv:2`) is 2 December, but comes out as `2026-02-12`.

2. **Reproduced output** (`sh bin/remind.sh imports/team-december.csv`, run read-only):
   ```
   REMIND 2026-02-12 Sprint planning
   REMIND 2026-04-12 Dentist
   REMIND 2026-09-12 Quarterly review
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
   Expected: 2026-12-02, 2026-12-04, 2026-12-09, 2026-12-15, 2026-12-24, 2026-12-31 (all valid, all December). The three bad ones are the input days 15/12, 24/12 and 31/12 (`imports/team-december.csv:5-7`), which are read as months.

3. **Matches the log** — `logs/remind.log:16-22`: the run started with `sh bin/remind.sh imports/team-december.csv` on 2026-12-01 and shows the same wrong `REMIND` dates and month errors. Log lines 1-14 (`--iso personal.txt` runs) show the non-calendar path working.

4. **The validator is not the problem** — `lib/dates.sh:12-17` correctly rejects month 15, 24, 31 and day 31 in November. It is doing its job on bad input. `lib/schedule.sh:8-10` only validates and prints. Changing these would hide the bug, not fix it.

5. **Entry point wiring** — `bin/remind.sh:7-11`: the `--iso` path (`cat "$@" | sh lib/schedule.sh`) skips import.sh entirely. The calendar path is `sh lib/import.sh "$@" | sh lib/schedule.sh`. So a fix in `lib/import.sh` cannot affect `--iso` users (e.g. `personal.txt`), which is the "don't break what works" requirement.

6. **Comment documents the intended format** — `lib/import.sh:3`: "The export writes dates as DD/MM/YYYY; days and months may lack a leading zero." and `README.md:8-9`: "dates the European way (day/month/year)". Both confirm the intent is day-first, so the fix matches the documented contract.

## Hypotheses
- **H1 (strong, the fix):** swapping the printf arguments to `d[3], d[2], d[1]` in `lib/import.sh:11` fixes all six entries. Test: rerun `sh bin/remind.sh imports/team-december.csv`. Expect six `REMIND 2026-12-xx` lines and no `ERROR` lines. Also rerun `sh bin/remind.sh --iso personal.txt` if present, to confirm no change (that path does not touch import.sh).
- **H2 (minor, check only):** the awk split on `,` ignores CSV quoting. A quoted text field containing a comma would still be kept intact by `sub(/^[^,]*,/, ...)` (only the first comma is removed), so this is probably harmless for the date. Not reproduced.
- **H3 (minor):** `printf` with `%02d` on day/month values that are not zero-padded works in awk, since awk parses `"09"` as decimal 9. Not a problem as far as I can see. Verified indirectly: `9/12/2026` parses without error.

## Open questions
- Is the `--iso` / `personal.txt` file present in the repo? It is referenced in the log but was not in the glob output (only `imports/team-december.csv` is present). I did not check whether other `imports/*.csv` files exist. Glob showed just the one CSV.
- Whether the team export ever uses ISO or US-format dates. The comment says DD/MM/YYYY only; I found no evidence otherwise.
- Whether `logs/remind.log` 2026-11-29 error (`invalid date 2026-11-31`) is a separate bug. It comes from the `--iso` path, which writes its own file. The `personal.txt` entry itself would have to be checked; `2026-11-31` is not a real date, so it is probably a typo in the input, not the code. Not investigated further.

## Where to look first
1. `lib/import.sh:11`: the printf argument order. This is the fix.
2. `imports/team-december.csv`: the input. Reference for expected output.
3. `logs/remind.log:15-23`: the failing run and its exact errors, to verify after the fix.
4. `lib/dates.sh`: do not change. It is correct.

## Not examined
- Git history: only one commit (`ad32fb8 task t3_elsewhere`), so there is no earlier version to compare.
- `personal.txt` and other `--iso` inputs: not present in the repo as far as I saw; not needed for the fix.
- No test suite exists in the repo (none found by glob), so verification has to be by running the script and checking output, as above.
- I did not modify any file in the repository. The only command run was `sh bin/remind.sh imports/team-december.csv`, which only writes to stdout.
