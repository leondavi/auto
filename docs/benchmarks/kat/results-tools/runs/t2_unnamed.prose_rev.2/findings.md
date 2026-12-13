# Findings

**Summary:** The bug is in `lib/rank.sh`. `sort` has no field separator set, so names containing a space break the sort keys. Loading and merging are correct: the totals in the repro output are right.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - There is no `-t`, so `sort` splits fields on blank-to-nonblank transitions, and both space and tab count as blanks.
   - For `Bo<TAB>69`, field 2 is `69`, which is fine.
   - For `Ana Lima<TAB>105`, field 1 is `Ana` and field 2 is `Lima<TAB>105`. Its numeric value is 0.
   - Every multi-word name therefore sorts as 0 points. They land at the bottom, ordered by key 1.
   - This matches the repro. `Bo 69`, `Dee 69` and `Eli 38` come first, then `Ana Lima 105`, `Carla de Souza 57` and `Femi Okafor 31`. Those three are in alphabetical order, not points order.
2. `repro.sh` output (run by me):
   ```
    1. Bo 69
    2. Dee 69
    3. Eli 38
    4. Ana Lima 105
    5. Carla de Souza 57
    6. Femi Okafor 31
   ```
   - The merged totals match a hand sum of `results/*.txt`: Ana 30+35+40=105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31.
   - Only the order is wrong.
3. The other stages look correct:
   - `lib/load.sh:6` converts `Name: points` to `name<TAB>points`. It handles multi-word names.
   - `lib/merge.sh` splits on tab with `awk -F'\t'`.
   - `lib/format.sh:3` is `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. It only numbers lines.
   - `bin/leaderboard.sh:8-12` is the pipeline.
   - `lib/merge.sh` prints its `for (p in pts)` output in unspecified order. That is harmless once rank sorts correctly.

## Hypotheses
- **Cause (high confidence):** the missing `-t` in `lib/rank.sh:3`.
- **Fix:** set the tab separator explicitly. POSIX `sh` has no `$'\t'`, so use the same trick as `load.sh`:
  ```sh
  tab=$(printf '\t')
  sort -t "$tab" -k2,2nr -k1,1
  ```
- **Test:** after the fix, `sh repro.sh` should give Ana Lima 105, Bo 69, Dee 69, Eli 38 (see the open question on ties), then Carla 57 and Femi 31 in the right places.
  - The expected order is Ana 105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31.
  - Bo and Dee are tied at 69 and should stay alphabetical.
- I did not run the fix, because I was told not to change files.

## Open questions
- Whether there are other cases, such as names containing a tab or a colon. I only checked the current data.

## Where to look first
- `lib/rank.sh:3`: the one-line fix.

## Not examined
- Git history: only one commit, so not useful.
- Locale effects on `sort`: not checked. Other edge cases, such as malformed lines, don't affect this bug.
