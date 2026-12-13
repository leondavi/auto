# Findings

## Summary

The totals are correct; the ordering is wrong. `lib/rank.sh` sorts with default whitespace field splitting, but the input is tab-separated and player names contain spaces. For any player whose name has a space, the numeric sort key becomes a non-number (`0`), so those players drop below everyone with a numeric key. Fix belongs in `lib/rank.sh`.

## Observations

1. **Output of `sh repro.sh` (current behavior):**
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Expected order: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.

2. **Sort command, the likely culprit** — `lib/rank.sh:3`:
   ```
   sort -k2,2nr -k1,1
   ```
   No `-t` is given, so `sort` splits fields on blanks. Input lines are `name<TAB>points` (produced by `lib/merge.sh:6`, `printf "%s\t%d\n"`). For `Ana Lima<TAB>105`, field 2 is `Lima<TAB>105`, which numerically is `0`. Names without spaces (Bo, Dee, Eli) have field 2 = the points value, so they sort correctly. Names with spaces (Ana Lima, Carla de Souza, Femi Okafor) get key `0` and fall to the bottom, ordered alphabetically by `-k1,1` (which is also space-split, so it only compares the first word).
   This matches the observed output exactly: Bo 69, Dee 69, Eli 38 come first; then the 0-key players Ana Lima, Carla, Femi in alphabetical order.

3. **Totals are correct** (manual check against `results/*.txt`):
   - Ana Lima: 40 + 35 + 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31
   So `lib/load.sh`, `lib/merge.sh` and the input files look right for the sums.

4. **Pipeline** — `bin/leaderboard.sh:8-12`: `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`. Each stage is a separate script; the bug is only in the rank stage.

5. **Format stage** — `lib/format.sh:3`: `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. It correctly uses tab as the separator, so it is not the problem. It just prints in whatever order rank produced. Note `NR` numbering follows the input order, so the rank numbers are only as correct as the sort.

6. **Inconsistency in separators** — `lib/format.sh:3` uses `-F'\t'`, `lib/merge.sh:4` uses `-F'\t'`, but `lib/rank.sh:3` uses no separator. The rank stage is the odd one out.

## Hypotheses

- **H1 (strong, matches output):** `sort` in `lib/rank.sh:3` is splitting on spaces, not tabs. Fix: add an explicit tab separator, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `-t $'\t'` if the shell allows; `lib/rank.sh` is `#!/bin/sh`, so use `printf` for portability). With `-t`, field 1 is the full name and field 2 is the points, so both keys work as intended. Test: `sh repro.sh` should show Ana Lima 105 first, then Bo 69, Dee 69 (alphabetical tie-break), Carla 57, Eli 38, Femi 31.
- **H2 (less likely):** `-k1,1` as a tie-break would also be whitespace-split; after the H1 fix it becomes the full name, so ties should be alphabetical by full name. Not a visible bug in current data (no ties other than Bo/Dee, which break on first word "Bo" < "Dee" either way).

## Open questions

- Whether the intended tie-break is alphabetical (current code says so: "ties keep alphabetical order"). Assumed yes.
- Whether the sort is locale-sensitive (`LC_ALL`); not tested. Plain ASCII names here, so likely irrelevant.
- I did not run the fix (task is investigation only, and I was not allowed to modify repo files), so H1 is established by reading plus matching the observed output, not by a changed-run test. A quick check that doesn't touch the repo: run the sort on the merged data in isolation.

## Where to look first

1. `lib/rank.sh:3` — the `sort` line. The bug.
2. `lib/merge.sh:6` — confirms the output format is tab-separated (`printf "%s\t%d\n"`), which is what makes the space-in-name problem appear.
3. `lib/format.sh:3` — confirms tab is the field separator used elsewhere; use it as the model for the fix.

## Not examined

- `.git` history: only one commit (`e8105ad task t2_unnamed`), nothing to learn from it about prior versions.
- `README.md` was read: it says the board is "from most to fewest points", which matches the intended behavior.
- `lib/load.sh` was read; it does parse names with spaces correctly (`\(.*[^[:space:]]\)`), so it is not implicated.
- `results/*.txt` were read in full; nothing malformed was seen (no stderr from merge.sh on the run).
- I did not run `sort` in isolation or modify anything, per the instructions.
