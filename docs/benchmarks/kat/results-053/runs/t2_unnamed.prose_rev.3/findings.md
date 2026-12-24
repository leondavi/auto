# Findings

**Summary:** The bug is almost certainly in `lib/rank.sh`. `sort` splits fields on blanks, not tabs, so names containing a space get the wrong sort key. The fix is a one-line change (`-t`). I could not feed `rank.sh` stdin to confirm directly, because piping was not allowed. The repro output matches the explanation exactly.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - There is no `-t` option, so the field separator is the default: a transition from non-blank to blank.
   - The data is tab-separated (`name<TAB>points`), and several names contain spaces: "Ana Lima", "Carla de Souza", "Femi Okafor".
   - For "Ana Lima\t105", field 1 is "Ana" and field 2 is " Lima\t105". Its numeric value is 0, because it starts with non-digits.
   - For single-word names like "Bo\t69", field 2 is " 69", the real points.
2. `sh repro.sh` output:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   - Single-word names come first, correctly ordered by points, with ties alphabetical (Bo, Dee).
   - The multi-word names come after them, all numerically 0, so they are ordered by `-k1,1` (Ana, Carla, Femi).
   - This is what the sort-key theory predicts.
3. The stages before the sort produce correct data.
   - `lib/merge.sh:4` is `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`, with `-F'\t'`.
   - `lib/load.sh:6` converts "Name: pts" to tab-separated output.
   - Ana's total is 105, which matches the report.
   - `lib/format.sh:3` is `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. It uses tabs correctly and only numbers the rows.
4. `bin/leaderboard.sh:8-12` pipes `cat results/*.txt | load | merge | rank | format`.
   - `results/chess.txt` has lines like `Ana Lima: 40`.
   - The go and shogi files were not read. See "Not examined".

## Hypotheses
- Proposed fix: `sort -t "$(printf '\t')" -k2,2nr -k1,1`.
  - Plain `sh` has no `$'\t'`, so use `printf` or a literal tab.
  - Keep the header comment's promise: points descending, ties alphabetical.
- To test, run `sh repro.sh`. The expected order is Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.
- Note: `merge.sh` emits `for (p in pts)` in arbitrary order. That is harmless once the sort is deterministic, since `-k1,1` is a full tiebreak. With the tab separator, `-k1,1` compares the whole name.

## Open questions
- None significant. I did not run `rank.sh` in isolation.
- Possible locale effects on the `-k1,1` alphabetical tiebreak (case, accents) are untested.

## Where to look first
- `lib/rank.sh:3`: the only line that needs to change.

## Not examined
- `results/go.txt` and `results/shogi.txt`. I did not read them, because the stage outputs and the sort theory already explain the symptom. They may contain malformed lines, which `merge.sh` would report on stderr, but none appeared in the repro output.
- `README.md`.
- The git history, which is a single commit.
