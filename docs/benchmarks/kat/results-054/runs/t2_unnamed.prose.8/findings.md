# Findings: weekly leaderboard order is wrong

## Summary
The totals are correct; the ordering is wrong. `lib/rank.sh` sorts on whitespace-separated fields, but the records are tab-separated and player names contain spaces. For multi-word names the sort key becomes the second word of the name (e.g. "Lima") instead of the points, so those players are treated as 0 points and sink. The fix belongs in `lib/rank.sh` (make the sort use a tab field separator).

## Observations (most important first)

1. **Sort key uses default field splitting, which breaks on names with spaces.** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   No `-t` is given, so fields split on blanks. For the line `Ana Lima<TAB>105`, field 1 is `Ana`, field 2 is `Lima`, and field 3 is `105`. Numeric sort of `Lima` gives 0.

2. **Data is correct before the sort.** Hand-summing the three result files gives:
   - Ana Lima 40+35+30 = 105
   - Bo 25+30+14 = 69
   - Dee 31+18+20 = 69
   - Carla de Souza 12+45 = 57
   - Eli 8+27+3 = 38
   - Femi Okafor 22+9 = 31

   Expected order: Ana Lima 105, Bo 69, Dee 69 (alphabetical tie), Carla de Souza 57, Eli 38, Femi Okafor 31.

3. **Actual output of `sh repro.sh` matches the predicted bug exactly:**
   Bo 69, Dee 69, Eli 38, Ana Lima 105, Carla de Souza 57, Femi Okafor 31.
   Eli (sort key 38) comes first among the non-zero keys. Ana Lima, Carla de Souza and Femi Okafor have keys "Lima", "de" and "Okafor", which numeric-sort to 0, so they fall to the bottom in alphabetical order. Bo and Dee are single-word names, so their keys are correct.

4. **Pipeline stages.** `bin/leaderboard.sh:8-11` runs `load.sh | merge.sh | rank.sh | format.sh`.
   - `lib/load.sh` (sed) converts `Name: points` to `name<TAB>points`. Its last command is `s/^...\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/`, so the tab is correct.
   - `lib/merge.sh` (awk, `-F'\t'`) emits `name<TAB>total`, correct for the names. Its output order is awk hash order, so it is not sorted; `rank.sh` is the only place that orders.
   - `lib/format.sh` prints `%2d. %-22s %5d` from `NR`, so it is fine once the order is right.

## Hypotheses
- **H1 (strong, consistent with all output):** the sort key bug in `lib/rank.sh:3`. Test: change the sort to use an explicit tab separator, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1`, then rerun `sh repro.sh`. Expected: Ana Lima 105 first, then Bo and Dee (69, alphabetical), Carla de Souza 57, Eli 38, Femi Okafor 31.
- Likely a fix in `lib/rank.sh` only. `load.sh`, `merge.sh` and `format.sh` look correct.
- Note: `printf '\t'` is used in `load.sh`, so the same idiom is already in the codebase. The tab is `\t` in the merge output, so `-t` with a literal tab is the right separator.

## Open questions
- None blocking. I did not run a fixed version (I was told not to modify the repo).
- Whether the locale affects the alphabetical tie-break (Bo before Dee) under `sort -k1,1`; the expected result above assumes plain byte order, which holds for these ASCII names.

## Where to look first
1. `lib/rank.sh:3`. This is the bug.
2. `bin/leaderboard.sh:8-11`, to confirm the stage order.
3. `results/*.txt`, to confirm the input totals.

## Not examined
- `lib/merge.sh` and `lib/format.sh` were read but not tested in isolation; I checked them by reading only, since the totals and the formatting are consistent with the expected output.
- No tests exist in the repo (none found by the file listing), so there is no test suite to run.
- Git history beyond the single commit `4a2fab9` was not examined.
