# Findings

- **Summary:** The bug is in `lib/rank.sh`. `sort` splits fields on any blank, not just the tab, so names containing a space (Ana Lima, Carla de Souza, Femi Okafor) are sorted on the wrong "points" field. The fix belongs there, as a one-flag change. I did not edit anything.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - There is no `-t`. GNU and BSD `sort` default to splitting fields at blank/non-blank transitions, so a space counts as a separator as well as the tab.
   - For `Bo<TAB>69`, field 2 is `69`, which is correct.
   - For `Ana Lima<TAB>105`, field 2 is `Lima<TAB>105`. Numeric parsing reads that as 0.
   - So every multi-word name gets key 0 and drops below the single-word names. Among themselves they fall back to key 1, alphabetical.
2. Output of `sh repro.sh` matches this exactly:
   ```
   1. Bo 69
   2. Dee 69
   3. Eli 38
   4. Ana Lima 105
   5. Carla de Souza 57
   6. Femi Okafor 31
   ```
   - The 0-key players (Ana, Carla, Femi) come last, in alphabetical order.
   - Bo and Dee tie at 69 and are correctly ordered alphabetically.
   - The true totals from `results/*.txt` are Ana 105 (30+35+40), Bo 69, Dee 69, Carla 57, Eli 38 and Femi 31. Ana should be first and Carla should be 4th.
3. The earlier stages are fine:
   - `lib/load.sh` emits `name<TAB>points`. Its regex keeps spaces inside the name.
   - `lib/merge.sh:4`, `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`, uses `-F'\t'` correctly and sums correctly.
   - `lib/format.sh:3` also uses `-F'\t'`.
   - `merge.sh` emits players in awk's arbitrary hash order. That is harmless once rank sorts correctly.

## Hypotheses
- Proven by reasoning and consistent with the output. The fix is `sort -t "$(printf '\t')" -k2,2nr -k1,1` in `lib/rank.sh`.
  - `$'\t'` is not POSIX `sh`, so use the `printf` form. `load.sh:3` already does `tab=$(printf '\t')`.
  - To test, run `sh repro.sh` and expect Ana Lima 105, then Bo 69 and Dee 69, then Carla 57, Eli 38 and Femi 31.
  - To test the stage alone, pipe `printf 'Ana Lima\t105\nBo\t69\n' | sh lib/rank.sh`.

## Open questions
- None significant. Ties order alphabetically through `-k1,1`. With `-t` set, that key is the whole name, which matches the comment in `rank.sh`.

## Where to look first
- `lib/rank.sh:3`, the only line that needs changing.

## Not examined
- `README.md` and git history. The bug is fully explained by the code, so I skipped them.
- I did not test on both GNU and BSD `sort`. `-t` is POSIX, so it should behave the same on both.
