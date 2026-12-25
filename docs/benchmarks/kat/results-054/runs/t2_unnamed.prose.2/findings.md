# Findings

## Summary

The totals are correct; the ordering is wrong. `lib/rank.sh` sorts with the default whitespace field splitting, so any name containing a space (Ana Lima, Carla de Souza, Femi Okafor) is sorted by its second word instead of its points, which is 0 for a non-numeric word. Those three players fall below the one-word names. The fix belongs in `lib/rank.sh`, not in `merge.sh` or `format.sh`.

## Observations

1. **Repro output** (`sh repro.sh`, run in the work folder):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Ana Lima (105) is 4th, and Carla de Souza (57) and Femi Okafor (31) are below Eli (38). Expected order is in Observation 3.

2. **Sort command** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   Input is tab-separated (`name<TAB>points`, produced by `lib/merge.sh`), but `sort` uses its default field separator, which is blank-to-non-blank transitions. For "Ana Lima<TAB>105", field 2 is `Lima`, not `105`. Numeric sort of `Lima`, `de`, `Okafor` gives 0. Single-word names (Bo, Dee, Eli) have the points as field 2, which is why they sort correctly. This explains the observed order exactly: Bo 69, Dee 69, Eli 38, then the three zero-key players in alphabetical order (Ana, Carla, Femi).

3. **Merge output is correct.** `lib/merge.sh:4-6` sums per name; hand-checked against `results/*.txt`:
   - Ana Lima: 40 + 35 + 30 = 105 (chess, go, shogi)
   - Bo: 25 + 30 + 14 = 69
   - Carla de Souza: 12 + 45 = 57
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Femi Okafor: 22 + 9 = 31

   Expected leaderboard (points desc, ties alphabetical): Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.

4. **Parser keeps the spaces.** `lib/load.sh:6` keeps the full name (`\(.*[^[:space:]]\)`) and uses a tab between name and points, so the tab delimiter is available for `sort` to use. The field separator is the only problem.

5. **Pipeline wiring**: `bin/leaderboard.sh:8-12` runs `cat results/*.txt | load | merge | rank | format`. `format.sh:3` prints `NR` as the rank, so the displayed numbers follow whatever order `rank.sh` produces.

## Hypotheses

- **Primary (strongly supported by the output):** the sort key is wrong for multi-word names. Fix: make `sort` split on the tab, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1` (a literal tab works too). With a tab separator, `-k1,1` is the full name and `-k2,2nr` is the points, so the existing tie-break keeps working.
  - Test: run `sh repro.sh` after the change. Expected order: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.
  - Also check that `-k1,1` with a tab separator does not sort on the points column. It should not, since the points are in field 2 and `-k1,1` only compares field 1.

- **Secondary (not seen in this data):** `merge.sh` iterates `for (p in pts)` with no defined order. Ties rely entirely on `sort -k1,1`, so output is deterministic only because `sort` runs after `merge`. Do not add a second sort in `merge.sh` or `format.sh`.

## Open questions

- Whether the intended tie-break for equal points is alphabetical by full name. The current code (`-k1,1`) does that, and the README doesn't say. The fix keeps it as-is.
- I did not confirm whether other locales change `sort` results for names with accents or case. This matters for ties only; it is not the reported bug.

## Where to look first

- `lib/rank.sh:3`: the sort command. This is the bug.
- `lib/merge.sh:4-6`: totals are correct, so no change needed here. Included because it is the only other place that produces the sort input.
- `lib/load.sh:6`: confirms that names keep their spaces and the output is tab-separated.

## Not examined

- `.git` history: I did not check whether `rank.sh` changed recently. The task asked for the cause, not the history.
- Test scripts: none exist in the repo (only `bin/`, `lib/`, `results/`, `repro.sh`, `README.md`).
- I did not run the fix, since I was told not to change repository files. The "expected" order above is hand-derived from the data and the sort logic, not run through a patched script.
- Whether `sh` on macOS `sort` behaves identically to GNU sort for `-t` with a tab. Both support `-t` and `-k` the same way for this use, but this was not tested.
