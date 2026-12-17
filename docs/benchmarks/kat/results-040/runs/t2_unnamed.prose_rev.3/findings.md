# Findings

- **Summary:** The bug is in `lib/rank.sh`. `sort` splits fields on blanks, not tabs, so names with spaces break the sort key. Loading and merging are correct: Ana's total is 105.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - No `-t` is given, so `sort` splits fields on blank-to-nonblank transitions (spaces and tabs). The input is `name<TAB>points`.
   - For one-word names (Bo, Dee, Eli) field 2 is the points. For "Ana Lima<TAB>105", field 2 is `Lima<TAB>105`, and for "Carla de Souza<TAB>57" it is `de Souza<TAB>57`. The numeric key then reads those as text, which is 0, or compares them wrongly.
   - Result: multi-word names sort as if their points were 0 or garbage.
2. Output of `sh repro.sh` (reproduced):
   ```
    1. Bo 69
    2. Dee 69
    3. Eli 38
    4. Ana Lima 105
    5. Carla de Souza 57
    6. Femi Okafor 31
   ```
   - Single-word names are ordered correctly among themselves. The multi-word names are out of place.
3. `lib/merge.sh:4`: `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`
   - It uses `-F'\t'`, so it handles spaces in names correctly.
   - The per-game inputs for Ana are chess 40, go 35 and shogi 30, which sum to 105. This matches the report, so merge is not the cause.
4. `lib/format.sh:3` uses `-F'\t'` and is fine. `lib/load.sh` produces tab-separated output and is fine. I didn't see malformed-line warnings on stderr.

## Hypotheses
- Proven by reading the code and by the repro output. The fix is `sort -t "$(printf '\t')" -k2,2nr -k1,1` in `lib/rank.sh`.
- Test: run `sh repro.sh`. Expected order is Ana Lima 105, Bo 69, Dee 69, Eli 38, Carla de Souza 57, Femi Okafor 31, but sorted by points: Ana 105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31. Bo comes before Dee on the alphabetical tie-break.
- `$'\t'` is not POSIX `sh`, so use `tab=$(printf '\t')`, as `lib/load.sh:3` does.

## Open questions
- None significant. I did not run the fix, since I may not change files.
- `sort` ordering of the `-k1,1` tie-break can depend on locale. This is probably not a concern here.

## Where to look first
- `lib/rank.sh`: the one-line fix.

## Not examined
- `README.md` and the full contents of `results/*.txt`. I only checked the Ana, Bo and Dee lines. The merge logic was read, not tested with edge cases such as duplicate names with different spacing.
