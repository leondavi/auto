# Findings: wrong weekly leaderboard order

## Summary
The bug is in the ranking step, `lib/rank.sh`. Its `sort` uses the default whitespace field separator, but the input is tab-separated, so any player whose name contains a space (Ana Lima, Carla de Souza, Femi Okafor) is sorted by the wrong field, and their totals are treated as 0. The totals themselves are correct; the merge step is fine. No files were changed.

## Observations

1. `lib/rank.sh:3` — `sort -k2,2nr -k1,1`
   The `-t` option is missing. Input from `lib/merge.sh` is `name<TAB>points`, but `sort` splits fields on blanks by default. For "Ana Lima\t105", field 2 is `Lima`, not `105`. `-n` reads `Lima` as 0.
   Players with a space in their name get key 0 and sink to the bottom (or wherever alphabetical order puts them among zeros). Players without a space (Bo, Dee, Eli) are sorted correctly.

2. Repro output (`sh repro.sh`, run at the start, unchanged files):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   This matches the bug report (Ana 105 shown 4th). Ana, Carla and Femi all get key 0 and are placed by name among themselves; Carla (57) is shown above Femi (31) only because both are 0 and "C" < "F".

3. `lib/merge.sh:4` — `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`
   Totals are correct. Checked by hand against `results/*.txt`:
   - Ana Lima: 40 + 35 + 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31

4. `lib/load.sh:6` — the sed turns `Name: points` into `name<TAB>points`. It correctly handles names with spaces (`Ana Lima: 40` → `Ana Lima<TAB>40`). Not the cause.

5. `lib/format.sh:3` — `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. Uses tab as the separator, so it is consistent with load/merge. Prints in input order, so it is not the cause, though it depends on rank.sh's order.

6. `README.md:8-9` — "adds up every player's points across all games and prints them from most to fewest points." This is the intended behaviour that is currently broken.

## Hypotheses

- **Primary (strong):** `lib/rank.sh` needs a tab field separator, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `sort -t $'\t'` is not POSIX sh, so use `printf` as `lib/load.sh` does). Expected result after fix: Ana Lima 105, Bo 69, Dee 69, Eli 38, Carla de Souza 57, Femi Okafor 31, with Bo before Dee on the tie (alphabetical).
- **How to test:** run the pipeline by hand up to rank, e.g. `cat results/*.txt | sh lib/load.sh | sh lib/merge.sh`, then compare `sort -k2,2nr -k1,1` vs. the tab-aware version on that output. Or just re-run `sh repro.sh` after the fix. (Note: `lib/rank.sh` reads stdin, so it can't be given a file argument; pipe into it.)

## Open questions

- I did not run the pipeline stage-by-stage; the diagnosis comes from reading the code plus the repro output. The sort behaviour is standard POSIX (default field separator is blank-to-non-blank transition), so I'm confident, but the next agent should confirm with the test above.
- Whether tie-breaking should stay alphabetical (current `-k1,1` intent) — the existing comment in `rank.sh:2` says ties keep alphabetical order, so keep it.

## Where to look first

1. `lib/rank.sh:3` — the `sort` command. Add tab as the field separator. This is the fix.
2. `lib/merge.sh` — confirmed correct; no change needed.
3. `repro.sh` / `bin/leaderboard.sh` — pipeline order, confirmed correct.

## Not examined

- `.git` history: not inspected. Not needed to locate the bug, and the repo is clean.
- Edge cases beyond the report (e.g. names with trailing spaces, duplicate-named players across files, `-` or `+` in points, empty results files). `load.sh` strips trailing spaces and skips comments/blank lines, and `merge.sh` warns on malformed lines to stderr. These look fine but were not tested with crafted input.
- No test suite exists in the repo (none found in the file listing), so no automated tests were run.
