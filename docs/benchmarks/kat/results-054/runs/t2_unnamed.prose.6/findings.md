# Findings: weekly leaderboard order is wrong

## Summary

The totals are correct; the sort is wrong. `lib/rank.sh` sorts with the default whitespace field splitting, but the pipeline passes `name<TAB>points`, and names contain spaces. For multi-word names the "points" key becomes the second word of the name, which is non-numeric, so `sort -k2,2nr` treats them as 0. Ana Lima (105) lands 4th as a result. The fix belongs in `lib/rank.sh`, not in the totals code.

## Observations

1. **Root cause: sort splits on spaces, not tabs.** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   The input lines are tab-separated (`lib/merge.sh:6` prints `"%s\t%d\n"`), and names like "Ana Lima" contain a space. With default separators, `Ana Lima<TAB>105` splits into fields `Ana`, `Lima`, `105`, so key 2 is `Lima`, not `105`.

2. **Output confirms it.** `sh repro.sh` output (run as-is, nothing changed):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Players with one-word names (Bo, Dee, Eli) sort correctly by points. The three multi-word names (Ana Lima, Carla de Souza, Femi Okafor) have key 2 = `Lima` / `de` / `Okafor`, numeric value 0, so they sink to the bottom of the group that is 0 and are ordered alphabetically among themselves (Ana, Carla, Femi). Ana is printed 4th, after Eli (38), exactly as the report describes. Carla (57) and Femi (31) are also out of order.

3. **Totals are correct** (checked by hand against `results/*.txt`):
   - Ana Lima: 40 (chess) + 35 (go) + 30 (shogi) = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31

   So `lib/load.sh`, `lib/merge.sh` and the input files are not the problem for the reported symptom.

4. **Format step is not the problem.** `lib/format.sh:3` prints `NR`, name and points in order; it just echoes whatever order it receives.

5. **Tie-break intent.** `lib/rank.sh:2` comment: "ties keep alphabetical order". Bo and Dee (69 each) are correctly ordered Bo, Dee. With the fix, the `-k1,1` key should also be tab-delimited so full names are compared.

## Hypotheses

- **H1 (strong, consistent with all output above):** `sort` needs `-t` set to a tab so that the points are field 2 and names are field 1. Proposed change to `lib/rank.sh:3`:
  `sort -t "$(printf '\t')" -k2,2nr -k1,1`
  (or `sort -t "$tab" ...` with `tab=$(printf '\t')` defined as in `lib/load.sh:3`.)
  Expected result after fix: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.
  Test: `sh repro.sh` and confirm that order. Note the tie Bo/Dee must still be Bo then Dee.

- **Test not run:** I did not apply the fix (task forbids editing repo files), so H1 is supported by reasoning and by the observed output but not verified by a changed run.

## Open questions

- None blocking. Possible locale effect on the alphabetical tie-break (e.g. case or accent ordering) is untested; the current names are all ASCII.

## Where to look first

- `lib/rank.sh:3` — the sort that is wrong (fix location).
- `repro.sh` / `bin/leaderboard.sh:8-12` — pipeline order, confirms rank runs on tab-separated `name<TAB>points` lines.
- `lib/merge.sh:6` — confirms the tab-separated output format that rank receives.

## Not examined

- `results/*.txt` were read in full (three small files); no other input was examined.
- `.git` history and the README beyond its description: not needed for the cause.
- No tests exist in the repo (none found by glob), so there is no test suite to run.
