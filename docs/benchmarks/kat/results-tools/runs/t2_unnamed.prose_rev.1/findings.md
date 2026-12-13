# Findings

**Summary:** The ranking step, `lib/rank.sh`, calls `sort` without `-t` set to a tab. Names that contain spaces therefore get the wrong sort key. The totals themselves are right: `repro.sh` shows Ana Lima as 105, and she is only misplaced.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - Without `-t`, `sort` splits fields on the transition from non-blank to blank, and leading blanks belong to the next field.
   - For a single-word name such as `Bo<TAB>69`, field 2 is `<TAB>69`, which sorts as 69.
   - For `Ana Lima<TAB>105`, field 1 is `Ana`. Field 2 is ` Lima<TAB>105`, which has no leading number and counts as 0 under `-n`.
   - Multi-word names (Ana Lima, Carla de Souza, Femi Okafor) therefore sort as if they had 0 points. This explains the observed order.
2. Output of `sh repro.sh`:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   - The single-word names come first and are ordered correctly among themselves.
   - The multi-word names come last, and they are ordered alphabetically by the `-k1,1` tiebreak, which is also split on the space.
   - Ana at 105 is 4th and Carla at 57 is 5th, so even the multi-word group is not ordered by points.
3. `lib/merge.sh:4-6` is not the cause. It splits on tab (`-F'\t'`) and sums per name. Its output order comes from `for (p in pts)` and is arbitrary, so `rank.sh` must do all the ordering.
4. `lib/format.sh:3` is not the cause. It uses `-F'\t'` and numbers the lines with `NR`.
5. `lib/load.sh:6` is not the cause. It builds `name<TAB>points`, and Ana's sum of 105 is displayed correctly.
6. `bin/leaderboard.sh:8-12` is the pipeline: `cat results/*.txt | load | merge | rank | format`.

## Hypotheses
- **Fix:** change `lib/rank.sh:3` to use a tab separator, for example:
  ```
  tab=$(printf '\t')
  sort -t "$tab" -k2,2nr -k1,1
  ```
  Avoid `$'\t'`, because `/bin/sh` may not support it. `load.sh:3` already uses the `printf` idiom.
- **Test:** run `sh repro.sh` after the change. The expected order is Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31, assuming the totals are as displayed.
- **Locale:** `-k1,1` may also be affected by locale collation. Consider `LC_ALL=C` if the tie order looks wrong. Bo and Dee are tied at 69 and already come out alphabetically.

## Open questions
- I did not run `rank.sh` on hand-made input to confirm the key splitting. The explanation fits the output and the documented `sort` behaviour.
- I did not check whether the `results/*.txt` files contain malformed lines. `merge.sh` would warn on stderr, and `repro.sh` printed no warnings.

## Where to look first
- `lib/rank.sh:3`, the one-line fix.

## Not examined
- `results/*.txt` contents, `README.md` and the git history. The cause is already explained by `rank.sh`, so I did not need them.
- `repro.sh` internals. I only ran it.
