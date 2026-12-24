# Findings

## Summary
The team calendar export is converted to ISO dates in `lib/import.sh`, and that conversion swaps day and month. It writes `YYYY-DD-MM` where the export is `DD/MM/YYYY`. Dates whose day is 12 or lower pass validation and come out as wrong but valid dates (e.g. 2/12/2026 becomes 2026-02-12). Dates whose day is 13 or higher are rejected as invalid months. The cause is one line in `lib/import.sh`; the validator and the `--iso` path are fine.

## Observations (most important first)

1. The swapped field order is in the import printf. The CSV says `DD/MM/YYYY` (`lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; ...`), and `split($1, d, "/")` puts day in `d[1]`, month in `d[2]`, year in `d[3]`. But the output format is:
   `lib/import.sh:11`: `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   That prints year, **day, month**, which is the reverse of ISO (`YYYY-MM-DD`). Expected order is `d[3], d[2], d[1]`.

2. The log shows the effect on the December run. `logs/remind.log`:
   - `logs/remind.log:17`: `REMIND 2026-02-12 Sprint planning` (source `2/12/2026`, should be 2026-12-02)
   - `logs/remind.log:18`: `REMIND 2026-04-12 Dentist` (source `4/12/2026`, should be 2026-12-04)
   - `logs/remind.log:19`: `REMIND 2026-09-12 Quarterly review` (source `9/12/2026`, should be 2026-12-09)
   - `logs/remind.log:20`: `ERROR dates: invalid date 2026-15-12 (month 15)` (source `15/12/2026`)
   - `logs/remind.log:21`: `ERROR dates: invalid date 2026-24-12 (month 24)` (source `24/12/2026`)
   - `logs/remind.log:22`: `ERROR dates: invalid date 2026-31-12 (month 31)` (source `31/12/2026`)
   - `logs/remind.log:23`: `done: 3 reminders, 3 errors`

   The three "valid" outputs are the "don't look right" ones; the three errors are the "rejected" ones. This matches the report exactly.

3. Source data, `imports/team-december.csv`, is all `DD/MM/YYYY` with a header, and the 2026-12 entries are the ones affected:
   - `imports/team-december.csv:2`: `2/12/2026,Sprint planning`
   - `imports/team-december.csv:3`: `4/12/2026,Dentist`
   - `imports/team-december.csv:4`: `9/12/2026,Quarterly review`
   - `imports/team-december.csv:5`: `15/12/2026,Office party`
   - `imports/team-december.csv:6`: `24/12/2026,Send gifts`
   - `imports/team-december.csv:7`: `31/12/2026,Year-end backups`

   Only the first column needs parsing; the export has no quoting, so the text is taken from `$0` (`lib/import.sh:9-10`) and keeps any commas.

4. The validator is correct and is not the cause. `lib/dates.sh:5-20` (`valid_iso`) checks month 1-12 and day against `days_in_month`. It correctly rejects the swapped values, which is why the errors show up. Its leap-year logic (`lib/dates.sh:27`) looks right.

5. The `--iso` path is separate and was working before the export was enabled. `bin/remind.sh:7-9` pipes the file straight to `lib/schedule.sh`, bypassing `import.sh`. The earlier personal-file runs in the log (`logs/remind.log:2-14`) show no errors for ISO input. A fix in `import.sh` alone should not affect it.

6. `bin/remind.sh:11` runs `import.sh | schedule.sh`, so the swap propagates straight through to `REMIND` lines.

7. Git history offers no clue: `git log` shows a single commit (`be8c8d6 task t3_elsewhere`), so there is no earlier version of `import.sh` to compare.

## Hypotheses

- **H1 (strong):** Swapping `d[1]` and `d[2]` in the `printf` at `lib/import.sh:11` is the whole bug. Test: change the argument order to `d[3], d[2], d[1]`, then run `sh bin/remind.sh imports/team-december.csv`. Expected: `REMIND 2026-12-02 Sprint planning`, `2026-12-04`, `2026-12-09`, `2026-12-15`, `2026-12-24`, `2026-12-31`, with no errors. Also run `sh bin/remind.sh --iso <file>` on a small known file before and after to confirm it is unchanged.
- **H2 (minor, check after the fix):** The `%02d` and `%04d` formats are fine for the current inputs. Inputs with extra spaces around the slashes (e.g. `2 / 12 / 2026`) would still be parsed by awk's numeric conversion, but that is not in the data; no action needed unless the export is known to do this.

## Open questions

- Is `imports/team-december.csv` also produced with a different date format in other exports? Only one export is in the repo, so this could not be checked.
- The log line `logs/remind.log:2` and onward shows `personal.txt` runs, but `personal.txt` is not in the repository. That file was not examined; it is presumably the `--iso` input.
- Should the three existing wrong December reminders (2026-02-12, 2026-04-12, 2026-09-12) be cleaned up in any downstream store? The log shows them as emitted; nothing in the repo records where they were sent.

## Where to look first

1. `lib/import.sh:11`: the `printf` argument order. This is the fix location.
2. `lib/import.sh:3`: the comment documenting DD/MM/YYYY input; it confirms the intended order.
3. `logs/remind.log:15-23`: the December run and its outputs, for before/after comparison.
4. `imports/team-december.csv`: source data to re-run against.

## Not examined

- `README.md` was read but only briefly; it contains no conflicting format spec.
- `.git` internals and the single commit's contents were not inspected beyond confirming it is the only commit.
- `lib/schedule.sh` was read but not traced in detail. It only receives `REMIND` lines; the bug is upstream of it, so it was not a suspect.
- No tests exist in the repo (none found in the file listing), so no test run was done. Nothing was executed; all findings are from reading the code and log.
- No files in the repository were changed.
