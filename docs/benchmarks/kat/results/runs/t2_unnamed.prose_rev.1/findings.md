# Findings

**Summary:** The bug is in `lib/rank.sh`. `sort` is not told the input is tab-separated, so multi-word names break the numeric key. The fix is a one-line change in that file. I did not apply it or run the fixed command.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - There is no `-t`, so sort splits fields on blank/non-blank transitions, not tabs.
   - For `Ana Lima<TAB>105`, field 1 is `Ana` and field 2 is ` Lima<TAB>105`. Key 2 is therefore the text "Lima<TAB>105", and `-n` reads it as 0.
   - For single-word names (`Bo<TAB>69`), field 2 is `<TAB>69`, which parses as 69.
   - So `Ana Lima` (105), `Carla de Souza` (57) and `Femi Okafor` (31) sort as 0 points, and only one-word names are ranked by points.
   - This matches the repro output: Bo 69, Dee 69, Eli 38, then Ana Lima 105, Carla de Souza 57, Femi Okafor 31. The tied-at-0 group falls back to alphabetical order.
2. The stages before rank look correct, judging from the code and the repro output (I did not dump the intermediate output).
   - `lib/load.sh:4-7` converts `Name: pts` to `name<TAB>pts`.
   - `lib/merge.sh:4`: `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }` sums per player with `-F'\t'`.
   - The totals shown are right: Ana 40+35+30 = 105, Bo 69, Carla 12+45 = 57.
   - `lib/format.sh:3` just numbers the lines in the order it receives them.
3. `lib/merge.sh:6` (`for (p in pts)`) emits players in arbitrary order, which is fine because rank sorts afterward.

## Hypotheses
Proven by reading the code and the repro output. Suggested fix in `lib/rank.sh`:
```sh
sort -t "$(printf '\t')" -k2,2nr -k1,1
```
Expected order after the fix: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. Bo and Dee tie at 69, so the alphabetical tiebreak applies.

To test, run `sh repro.sh` after the change.

## Open questions
- I did not run the fixed command (the sandbox refused a compound command containing a quoted `sort`). The expected order above is derived by hand, not observed.
- Locale: `sort -k1,1` tiebreak is locale-dependent. This does not affect the current data.

## Where to look first
`lib/rank.sh` (the only line needing change).

## Not examined
- Other files. They were small and read in full, but I did not trace edge cases such as names containing colons or non-numeric points.
- git history.
