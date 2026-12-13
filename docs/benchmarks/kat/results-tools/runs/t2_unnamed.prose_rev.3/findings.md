# Findings

- **Summary:** The bug is in `lib/rank.sh`. `sort` splits fields on whitespace, so names with spaces shift the points column. Load and merge look correct. I didn't edit any repo files.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - There is no `-t` option, so `sort` splits fields on blank-to-nonblank transitions, not on tabs.
   - For `Ana Lima<TAB>105`, field 2 is `Lima<TAB>105`. For `Bo<TAB>69`, field 2 is `69`.
   - A numeric sort of `Lima<TAB>105` reads it as 0 because it starts with a letter. That puts Ana Lima, Carla de Souza and Femi Okafor (all multi-word names) at the bottom or out of order.
2. `sh repro.sh` output:
   ```
    1. Bo 69
    2. Dee 69
    3. Eli 38
    4. Ana Lima 105
    5. Carla de Souza 57
    6. Femi Okafor 31
   ```
   - Single-word names come first, ordered by points. Multi-word names come after them, in an order that looks like name order (Ana, Carla, Femi), not points order.
   - Carla (57) is ranked below Eli (38 is lower, but Eli comes first), so the output is wrong beyond Ana.
3. `lib/load.sh` (checked on `results/go.txt`) correctly outputs `Ana Lima<TAB>35` and so on, with a real tab between the name and the points.
4. `lib/merge.sh:3-7` splits on tab with `-F'\t'` and sums points per name. It prints a tab-separated `name<TAB>points` line, so the data reaching rank.sh is fine.
   - Running merge.sh directly on raw result files skips every line as malformed. That is expected, because it needs load.sh output first, and it isn't the bug.
5. `lib/format.sh:3` uses `-F'\t'` and numbers lines by `NR`. It is fine.
6. `bin/leaderboard.sh:8-12` pipes `cat results/*.txt` through load, merge, rank and format in that order.

## Hypotheses
- Cause: `rank.sh` is missing `-t` with a tab. I'm confident, but I haven't run the fix because I'm not allowed to edit files.
- Proposed fix for `lib/rank.sh:3`:
  ```
  sort -t "$(printf '\t')" -k2,2nr -k1,1
  ```
  - `$'\t'` is not POSIX sh, so use the `printf` form, as `load.sh:3` does.
- Test: run `sh repro.sh`. Expected order is Ana Lima 105, then Bo and Dee at 69 (Bo first by alphabetical tie-break), then Carla 57, Eli 38 and Femi 31.
- I haven't confirmed the other players' totals by hand. Check them against `results/*.txt`.

## Open questions
- None significant. I didn't run the sort fix to confirm the exact output.

## Where to look first
- `lib/rank.sh:3` is the fix site, a one-line change.

## Not examined
- `README.md` and the contents of `results/*.txt` beyond `go.txt` and `chess.txt` (via merge). I didn't need them.
- Whether any result files contain names that are duplicates apart from case or whitespace. Nothing pointed that way.
- The git history, which has a single commit.
