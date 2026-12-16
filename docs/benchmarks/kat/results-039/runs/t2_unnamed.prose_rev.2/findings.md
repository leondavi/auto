# Findings

**Summary:** The bug is in `lib/rank.sh`. `sort` splits fields on blanks, but the data is tab-separated and names can contain spaces. `-k2` is therefore the wrong field for multi-word names. I did not run the fix.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`. There is no `-t` option, so `sort` uses its default field separator, which is the transition from non-blank to blank. For "Ana Lima<TAB>105", field 1 is "Ana" and field 2 is "Lima<TAB>105". The numeric key then reads "Lima..." as 0. For the single-word names (Bo, Dee, Eli), field 2 is the points, so they sort correctly.
2. `sh repro.sh` output (current, wrong):
   ```
   1. Bo 69
   2. Dee 69
   3. Eli 38
   4. Ana Lima 105
   5. Carla de Souza 57
   6. Femi Okafor 31
   ```
   The single-word names come first in correct order. The multi-word names (Ana Lima, Carla de Souza, Femi Okafor) come after them, in the order of the first-key comparison, which is not by points. This matches the symptom: Ana Lima is 4th, and the others are out of order too.
3. `lib/merge.sh:6`: `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`. The output is tab-separated and in awk's arbitrary order. It is correct, and it relies on rank.sh to sort.
4. `lib/load.sh:6` produces `name<TAB>points`. Names with spaces are kept intact, so the tab is the only reliable delimiter.
5. `lib/format.sh:3` uses `-F'\t'`, so it is consistent with tab-separated data.
6. `bin/leaderboard.sh:8-12` runs the pipeline `cat results/*.txt | load | merge | rank | format`.

## Hypotheses
The fix is to make `sort` split on tab. For example, change `lib/rank.sh:3` to:
`sort -t "$(printf '\t')" -k2,2nr -k1,1`
A literal tab as the `-t` argument also works. Test: run `sh repro.sh` and expect Ana Lima (105) first, then Bo and Dee (69, tied, alphabetical), then Carla de Souza 57, Eli 38, Femi Okafor 31. The fix is confirmed if the output matches that order. The expected order is my own sum from the totals above, not a separate check.

## Open questions
- I did not check the totals in `results/*.txt` against the reported 105 for Ana Lima. The repro already shows 105, so the merging looks right.
- I did not verify whether any names are malformed in the result files, for example case or whitespace variants that would split one player into two. merge.sh would print a "skipped malformed line" warning to stderr, and none appeared in the repro output.

## Where to look first
- `lib/rank.sh:3`. This is the fix location.

## Not examined
- `results/*.txt` contents and README.md. The repro output already shows the totals, so I did not read them.
- I did not run `rank.sh` on sample input to confirm the sort behaviour. The diagnosis comes from reading the code and matching the repro output.
