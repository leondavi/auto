# Findings

- **Summary:** Cause found and reproduced. `lib/import.sh` mixes up day and month when it turns the DD/MM/YYYY export into ISO dates. Valid entries with day ≤ 12 come out as the wrong date (2/12 → 2026-02-12). Entries with day > 12 get a "month" above 12 and `dates.sh` rejects them. The fix belongs in `lib/import.sh:11` only. `dates.sh` and `schedule.sh` are correct.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. `split($1, d, "/")` on `D/M/YYYY` gives d[1]=day, d[2]=month, so the line prints YYYY-DD-MM. It should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` README.md:8-9 says the same (European day/month/year). So the documented format agrees with fix 1.
3. Reproduced with `sh bin/remind.sh imports/team-december.csv`:
   ```
   REMIND 2026-02-12 Sprint planning      (should be 2026-12-02)
   REMIND 2026-04-12 Dentist              (should be 2026-12-04)
   REMIND 2026-09-12 Quarterly review     (should be 2026-12-09)
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
   This output matches the 2026-12-01 errors in logs/remind.log.
4. The `--iso` path (`bin/remind.sh:9`) skips import.sh, so it is not affected. The log entry `2026-11-29 ERROR dates: invalid date 2026-11-31 (day 31)` comes from personal.txt. It is a correct rejection (November has 30 days), not a bug. Leave `dates.sh` as it is.

## Hypotheses
None open. Check after the fix: running the command in observation 3 should print 6 REMIND lines dated 2026-12-02, 04, 09, 15, 24 and 31, with no errors.

## Open questions
- `personal.txt` is not in the repo, so the `--iso` path can't be rerun as it was in the log. An `--iso` test file has to be made outside the repo (or as a heredoc).
- import.sh splits on commas, but `text` keeps everything after the first comma, so text containing commas is fine. Quoted CSV fields are not handled. That is not part of this report.

## Where to look first
- `lib/import.sh:11`: swap `d[1]` and `d[2]`. That is the whole fix.

## Not examined
- Very little else: the repo is 4 small scripts and all of them were read. There are no tests in the repo.
