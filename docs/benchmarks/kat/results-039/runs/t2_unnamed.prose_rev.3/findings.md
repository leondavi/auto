# Findings

**Summary:** The ranking step `lib/rank.sh` calls `sort` without `-t` set to a tab. `sort` splits fields on blanks, so names that contain a space are split too, and the points key is read from the wrong place. Totals from load and merge look correct, but I did not print them separately.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - There is no `-t` option, so fields are split on blank-to-nonblank transitions.
   - For `Ana Lima<TAB>105`, field 2 is `Lima<TAB>105`. Numeric sort reads that as 0.
   - Single-word names (Bo, Dee, Eli) have the points as field 2, so they sort correctly.
   - Multi-word names (Ana Lima, Carla de Souza, Femi Okafor) are sorted wrongly.
   - Carla de Souza has field 2 = `de`, which is also 0.
2. `sh repro.sh` output matches that explanation. Bo 69, Dee 69, Eli 38 come first, then Ana Lima 105, Carla de Souza 57, Femi Okafor 31. The three multi-word names sit at the bottom, ordered by name, as if their points were all 0.
3. `lib/merge.sh:4`: `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`
   - It uses `-F'\t'`, so it handles names with spaces correctly.
   - The summed totals (Ana 105 and so on) appear in the output, so the merge looks right.
4. `lib/format.sh:3` uses `-F'\t'` and is fine.
5. `lib/load.sh` is the earlier step. Its output goes into merge, and merge reports no "skipped malformed line" messages in the repro run. I did not run it separately.
6. `bin/leaderboard.sh:8-12` wires the pipeline as cat, then load, merge, rank and format.

## Hypotheses
The cause is `lib/rank.sh:3`. The fix is to change it to `sort -t "$(printf '\t')" -k2,2nr -k1,1`.
- Do not write `-t '\t'`, because POSIX `sort` does not interpret the escape.
- Test with `sh repro.sh`. Ana Lima (105) should come first and Carla de Souza (57) should come before Eli (38).
- Bo and Dee both have 69, so they should stay in alphabetical order.

## Open questions
- Whether other data has names that contain a tab. This is unlikely.
- Whether `results/*.txt` has malformed or odd lines. Merge printed no skip messages in the repro run, so probably not.

## Where to look first
- `lib/rank.sh:3`. This is the only place the fix belongs.

## Not examined
- The contents of `results/*.txt` beyond chess.txt, and `README.md`. The evidence already points at rank.sh.
- I ran `merge.sh` on raw chess.txt, which is not valid input because it skips the load step. That test told me nothing, so ignore it.
- The sort fix itself. I could not edit files, so it is untested.
