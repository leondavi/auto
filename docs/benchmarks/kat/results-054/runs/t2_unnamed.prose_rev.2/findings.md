# Findings

**Summary:** The bug is in `lib/rank.sh`. `sort` has no `-t` option, so it splits fields on blanks rather than on the tab. Names containing a space (Ana Lima, Carla de Souza, Femi Okafor) get the wrong sort key. Load and merge are correct. I did not edit any repo file.

## Observations
- `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
  - There is no `-t`, so the default field separator is the blank-to-nonblank transition.
  - For "Ana Lima<TAB>105", field 1 is "Ana" and field 2 is "Lima<TAB>105".
  - `-k2,2nr` reads that as a number, finds no leading digits, and gives 0. Ana therefore sorts below everyone with a one-word name.
  - Bo, Dee and Eli have no space in their names, so their field 2 is the points value and they sort correctly.
- `sh repro.sh` output:
  ```
   1. Bo                        69
   2. Dee                       69
   3. Eli                       38
   4. Ana Lima                 105
   5. Carla de Souza            57
   6. Femi Okafor               31
  ```
  - The one-word names come first, in correct order.
  - The multi-word names follow with key 0, so they fall back to the last-resort whole-line comparison.
  - Whole-line order is Ana, Carla, Femi, which is also alphabetical.
- Expected totals, summed by hand from `results/*.txt`:
  - Ana 40+35+30 = 105
  - Bo 25+30+14 = 69
  - Dee 31+18+20 = 69
  - Carla 12+45 = 57
  - Eli 8+27+3 = 38
  - Femi 22+9 = 31
  - The values shown by repro match, so `lib/load.sh` and `lib/merge.sh` produce correct data.
- `lib/merge.sh:6` emits `"%s\t%d\n"` (tab-separated), and `lib/format.sh:3` reads with `-F'\t'`. Tab is the real delimiter throughout the pipeline.
- `lib/load.sh:6` converts `Name: points` into `name<TAB>points`, handling spaces inside names correctly.

## Hypotheses
- Proven by reading plus the output pattern. The fix belongs in `lib/rank.sh`: set the separator to a tab, e.g.
  ```
  tab=$(printf '\t')
  sort -t "$tab" -k2,2nr -k1,1
  ```
  - POSIX `sh` has no `$'\t'`, and `load.sh` already uses the `printf` idiom.
  - Expected order after the fix: Ana 105, Bo 69, Dee 69 (tie, alphabetical), Carla 57, Eli 38, Femi 31.
- To test, run `sh repro.sh` after the change. You can also run `sh lib/rank.sh` on the merge output with `sh bin/leaderboard.sh results`.

## Open questions
- The `sort` locale and platform (macOS) were not checked. `-t` with a tab is portable, so this should not matter.
- Tie order depends on `-k1,1`, which is locale collation. This is not a concern for the current data.

## Where to look first
- `lib/rank.sh:3`, the only line that needs changing.

## Not examined
- `lib/format.sh` and `bin/leaderboard.sh` were read and look fine. The malformed-line path in `merge.sh` was not exercised.
- No tests exist in the repo (none seen in `ls`), so there is no test suite to run.
