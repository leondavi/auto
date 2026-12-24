# Findings: weekly leaderboard order is wrong

**Summary:** The totals are correct (merge adds per-player points correctly). The bug is the sort in `lib/rank.sh`: it uses default whitespace field splitting, so any name containing a space is split at that space and sorted on the wrong field. Players with multi-word names (Ana Lima, Carla de Souza, Femi Okafor) get a sort key of 0 or a word from the name instead of their points. The fix belongs in `lib/rank.sh`.

## Observations

1. `lib/rank.sh:3` — `sort -k2,2nr -k1,1`
   - No `-t` option, so the field separator is the default (blanks and tabs). Input lines are `name<TAB>points`, e.g. `Ana Lima<TAB>105`. Splitting on blanks gives `Ana` / `Lima` / `105`, so `-k2,2` selects `Lima`, which numerically sorts as 0. For `Carla de Souza<TAB>57` the key is `de` (0). For `Femi Okafor<TAB>31` the key is `Okafor` (0).
   - Single-word names (`Bo<TAB>69`, `Dee<TAB>69`, `Eli<TAB>38`) split correctly, so they sort by points.
   - `lib/rank.sh:2` comment says "Order players by points, most first; ties keep alphabetical order." The code does not do the first part for multi-word names.

2. Actual output of `sh repro.sh` (run twice, identical):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Ana Lima (105) appears 4th; Carla de Souza (57) appears 5th, below Eli (38). Keys seen by rank.sh: Bo 69, Dee 69, Eli 38, Ana Lima 0, Carla de Souza 0, Femi Okafor 0. The three zero-key players are then ordered alphabetically by the `-k1,1` tiebreak, which is consistent with the output.

3. Expected correct order (computed by hand from `results/*.txt`):
   Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.

4. `lib/merge.sh:4-6` correctly sums points. Checked by hand against `results/`:
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105 ✓
   - Bo: 25 + 30 + 14 = 69 ✓
   - Dee: 31 + 18 + 20 = 69 ✓
   - Eli: 8 + 27 + 3 = 38 ✓
   - Carla de Souza: 12 + 45 = 57 ✓
   - Femi Okafor: 22 + 9 = 31 ✓
   So the input to rank.sh is right; only the sort is wrong.

5. `lib/format.sh:3` prints `NR`-based ranks, so it is correct given input order. It also uses `%-22s` for names, which is fine for these names.

## Hypotheses

- **Main (high confidence):** Missing field separator in `lib/rank.sh:3`. Fix: set the separator to a tab, e.g.
  `sort -t "$(printf '\t')" -k2,2nr -k1,1`
  (or `sort -t "$(printf '\t')" -k2,2,nr -k1,1`; both sort the points field numerically descending). With `-t` set to a tab, `-k1,1` also takes the full name including spaces, so the alphabetical tiebreak still works.
- **How to test:** After the change, `sh repro.sh` should print Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. Note that Bo and Dee tie at 69, and alphabetical order puts Bo first; that is expected.
- **Not yet tested:** I did not run the fix. Piping commands were refused in this run, so I could not run `lib/rank.sh` on a test input. Verification has to be done by re-running `sh repro.sh` after the change.

## Open questions

- Whether `results/` files can contain tabs or trailing spaces in names. `lib/load.sh:4-6` strips trailing whitespace and converts `Name: points` to a tab-separated line, so names are assumed to be free of tabs. Not checked against more data.
- Whether the test suite (if any) expects a specific sort flag form. No tests were found in the file listing.

## Where to look first

1. `lib/rank.sh:3` — the sort command. This is the bug.
2. `repro.sh` and `bin/leaderboard.sh:8-12` — the pipeline order (load → merge → rank → format). Confirmed correct, so no change needed there.
3. `results/*.txt` — source data. Confirmed correct.

## Not examined

- `.git` history: not checked for recent changes to `lib/rank.sh`, since the repo status was clean at start and the bug is visible in the current source.
- Locale-specific collation of `sort -k1,1` for non-ASCII names: not relevant to the reported symptom.
- Repo has no test files in the listing; I did not look for hidden test harnesses.
