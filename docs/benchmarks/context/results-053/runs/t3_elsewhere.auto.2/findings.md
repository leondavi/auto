# Findings

**Summary:** The day and month come out swapped in `lib/import.sh`. Day/month/year (DD/MM/YYYY) dates become YYYY-DD-MM. So days 13 and up fail as "month N", and days 1 to 12 come out as the wrong date (12 Dec → 2026-02-12 and so on). The fix belongs in `lib/import.sh:11` only. `dates.sh` and `schedule.sh` are correct, and the `--iso` path already works.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. After `split($1, d, "/")` on `D/M/YYYY`, d[1] is the day and d[2] is the month. The printf writes year-d[1]-d[2], which is year-DAY-MONTH. It should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` This comment states the intended format and matches the README (`README.md:8-9`).
3. `logs/remind.log:17`: `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning`. The CSV has `2/12/2026` (`imports/team-december.csv:2`), so this date was swapped, not rejected. This explains "don't look right". Lines 18 and 19 show the same thing (2026-04-12, 2026-09-12).
4. `logs/remind.log:20`: `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)`. The same happens for 24 and 31 at lines 21 and 22.
5. `logs/remind.log:10`: `2026-11-29T07:00:01Z ERROR dates: invalid date 2026-11-31 (day 31)`. This comes from the `--iso personal.txt` run, so it is a real bad date in the user's input. It has nothing to do with the export. Don't "fix" the validator to accept it.
6. `lib/dates.sh:11`: `  m=${m#0}; d=${d#0}`. This strips the leading zero, so `08` and `09` are never read as octal. The validator looks fine.

## Hypotheses
- Proven by reading the code against the log: the argument order at import.sh:11 is the only cause. Test: after the fix, `sh bin/remind.sh imports/team-december.csv` should print 6 lines (2026-12-02, -04, -09, -15, -24, -31) with no errors. Also check that `--iso` is unaffected, since it never calls import.sh.

## Open questions
- `personal.txt` isn't in the repo, so I couldn't re-run the `--iso` path against real data. It doesn't touch import.sh anyway.
- Text fields containing commas are kept by the `sub()` at import.sh:10. No quoted-CSV handling, but that's outside this bug.

## Where to look first
- `lib/import.sh:11`: swap `d[1]` and `d[2]`.

## Not examined
- I didn't run the scripts (I reasoned from the code and the log). The next agent should run the test command above.
