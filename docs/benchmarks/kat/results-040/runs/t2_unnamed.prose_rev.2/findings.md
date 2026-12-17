# Findings

**Summary:** The ranking step `lib/rank.sh` calls `sort` without a tab field separator, so multi-word names (e.g. "Ana Lima") shift the fields and the points column is misread. This is very likely the cause. I did not run a fixed version (I'm not allowed to modify files).

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - No `-t` is given. GNU/BSD sort splits fields on blank-to-nonblank transitions, but the data is `name<TAB>points`.
   - For "Ana Lima<TAB>105", field 2 is "Lima<TAB>105", not "105". For "Bo<TAB>69", field 2 is "69".
   - With `n`, "Lima<TAB>105" parses as 0, so Ana sorts as 0 points. Likewise "Carla de Souza" (field 2 = "de") and "Femi Okafor" (field 2 = "Okafor") count as 0.
   - The `-k1,1` tiebreak is also wrong, since it only covers the first word.
2. Output of `sh repro.sh` (the first line is the first column of the file):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   - The single-word names (Bo 69, Dee 69, Eli 38) come first and are sorted correctly.
   - The multi-word names come after them, sorted by name, because their numeric key is 0. This matches observation 1.
   - The points are summed correctly (Ana = 105), so the data before `rank.sh` is fine.
3. `lib/merge.sh:4`: `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`. It uses `-F'\t'` and sums correctly. `lib/merge.sh:6` emits in `for (p in pts)` order, which is arbitrary, so `rank.sh` must do all the ordering.
4. `lib/format.sh:3`: `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. It uses tabs correctly and just numbers the lines. It is not at fault.
5. `lib/load.sh:6` converts "Name: points" to name<TAB>points, using a literal tab from `tab=$(printf '\t')`. It looks fine, since merge accepted the lines. No malformed-line messages appeared on stderr.
6. `bin/leaderboard.sh:8-12` is the pipeline `cat "$dir"/*.txt | load | merge | rank | format`. Nothing is wrong here.

## Hypotheses
- Fix: change `lib/rank.sh:3` to `sort -t "$(printf '\t')" -k2,2nr -k1,1`. POSIX sort has no `$'\t'`, so use `printf`.
- Test: after the fix, `sh repro.sh` should show Ana Lima 105 first, then Bo 69 and Dee 69 (alphabetical), Carla de Souza 57, Eli 38, Femi Okafor 31.
- Check that Bo and Dee tie at 69 and stay alphabetical.

## Open questions
- I did not run `sort` by hand to confirm the field splitting. The observed ordering is consistent with it.
- Locale could affect the `-k1,1` tiebreak. I did not check this.

## Where to look first
- `lib/rank.sh:3`. This is the only line that needs changing.

## Not examined
- `results/*.txt` in detail. The sums look right, but I did not check for odd lines such as comments, odd spacing or duplicate names with different spelling.
- `README.md`.
