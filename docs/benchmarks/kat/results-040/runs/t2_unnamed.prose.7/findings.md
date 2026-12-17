# Findings: weekly leaderboard order is wrong

## Summary
The totals are correct; the ordering is wrong. `lib/rank.sh` sorts with the default whitespace field separator, but the records are tab-separated and the player names contain spaces. For any name with a space, the sort key becomes the second word of the name instead of the points, so those players are treated as 0 points. The fix belongs in `lib/rank.sh` (add a tab field separator to `sort`).

## Observations (most important first)

1. `lib/rank.sh:3` — `sort -k2,2nr -k1,1`
   No `-t` option is given, so `sort` splits fields on blanks. `Ana Lima<TAB>105` becomes fields `Ana`, `Lima`, `105`, so `-k2,2` keys on `Lima`, which is non-numeric and sorts as 0. The same happens to `Carla de Souza` (key `de`) and `Femi Okafor` (key `Okafor`).

2. Current output of `sh repro.sh` (run by me, unchanged):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Bo, Dee and Eli (single-word names) are ordered correctly among themselves. The three spaced names all sit below them with key 0, in alphabetical order. This matches the bug exactly.

3. Totals are correct (checked against `results/*.txt` by hand):
   - Ana Lima: 30 (shogi) + 35 (go) + 40 (chess) = 105
   - Bo: 14 + 30 + 25 = 69
   - Dee: 20 + 18 + 31 = 69
   - Eli: 3 + 27 + 8 = 38
   - Carla de Souza: 45 + 12 = 57
   - Femi Okafor: 9 + 22 = 31

4. `lib/merge.sh:4-6` — `awk -F'\t'` sums correctly with tab splitting, and the `printf "%s\t%d\n"` output is tab-separated. No malformed-line messages appeared. So the tab format is intact up to `rank.sh`.

5. `lib/load.sh:6` — the regex `s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/` correctly produces `name<TAB>points` (names keep their internal spaces). The loader is not the problem.

6. `lib/format.sh:3` — `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'` prints in input order, so it faithfully shows the wrong order from rank. Not a bug in itself.

7. Minor: `lib/rank.sh:3` tie-break `-k1,1` also uses whitespace splitting, so for tied players it compares only the first word of the name. Fixing the separator fixes this too.

## Hypotheses
- **Primary (strongly supported by the evidence above):** missing field separator in `lib/rank.sh`. Fix: `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `sort -t $'\t'` if bash-compatible; the scripts are `#!/bin/sh`, so use `printf` as `load.sh` does). Verification: after the change, `sh repro.sh` should list Ana Lima (105) first, then Bo and Dee (69, alphabetical), Carla de Souza (57), Eli (38), Femi Okafor (31).
- To test without editing: `sh lib/load.sh < results/chess.txt | ...` is not usable as-is because of the no-pipe restriction; instead just reason from the outputs above, or run the pipeline stage by stage after the fix.

## Open questions
- None about the cause. Whether the intended tie-break for equal points is alphabetical by full name (the comment in `rank.sh:2` says "ties keep alphabetical order") — with the tab fix this holds for full names.

## Where to look first
- `lib/rank.sh:3` — the sort command with no `-t`. This is the cause.
- `lib/merge.sh` and `lib/load.sh` — confirmed correct; only check if the fix does not restore the expected order.

## Not examined
- `bin/leaderboard.sh` and `repro.sh` were read in full; they only wire the stages together and contain nothing wrong.
- I did not run the fixed pipeline, because I was told not to change repository files. The fix itself is untested.
- `README.md` and the `.git` history were not read; they might document the intended ordering or a prior change to `rank.sh`.
- Per-file parsing edge cases (e.g. names with colons or trailing whitespace) were not explored beyond the regex in `load.sh`.
