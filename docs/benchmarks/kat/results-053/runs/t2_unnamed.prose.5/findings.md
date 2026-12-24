# Findings: weekly leaderboard order is wrong

## Summary
The totals are correct (Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31). The ordering is wrong because the sort step splits fields on whitespace, so any name containing a space is cut apart and sorted by its second word. Fix belongs in `lib/rank.sh` (the sort key/separator), not in the merge or format stages.

## Observations (most important first)

1. **Sort uses default whitespace field splitting, but names contain spaces.** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   The `merge` stage emits `name<TAB>points`, e.g. `Ana Lima<TAB>105`. Without `-t '\t'`, sort splits on blanks, so field 1 of "Ana Lima\t105" is `Ana`, field 2 is `Lima`, and the points value is field 3. The `-k2,2nr` key therefore compares the surname (or the second word) numerically, which is 0 for every non-numeric word.

2. **Consequence visible in the output.** `sh repro.sh` output (run by me):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   - Players with one-word names (`Bo`, `Dee`, `Eli`) have a numeric key, so they sort correctly among themselves.
   - Multi-word names (`Ana Lima`, `Carla de Souza`, `Femi Okafor`) get key 0 (`Lima`, `de`, `Okafor` are non-numeric), so they fall to the bottom group, ordered only by the tie-breaker `-k1,1` (first word: Ana < Carla < Femi). That exactly matches the output order of those three.
   - Eli (38) appears above Carla (57), which is a second out-of-order pair, consistent with the same cause.

3. **Stage inputs/outputs (for reference).**
   - `bin/leaderboard.sh:8-12`: `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`.
   - `lib/load.sh:6`: the sed turns `Name: points` into `name<TAB>points`. Names keep internal spaces (`Ana Lima`, `Carla de Souza`, `Femi Okafor`), so the tab is the only reliable separator.
   - `lib/merge.sh:4-6`: awk sums per name and prints `"%s\t%d"` with `for (p in pts)`. Output order from awk's `for-in` is unspecified, which is why the sort is needed at all; it is not itself a bug.
   - `lib/format.sh:3`: `printf "%2d. %-22s %5d\n", NR, $1, $2` uses awk's default FS, but `-F'\t'` is set, so names with spaces are read correctly here. The format stage is fine.

4. **Totals check.** From `results/*.txt` (`chess.txt:2-7`, `go.txt:2-6`, `shogi.txt:2-6`):
   - Ana Lima: 40 + 35 + 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31
   
   The merge output matches these, so the bug is not in load or merge.

## Hypotheses

- **H1 (primary, strongly supported):** `lib/rank.sh:3` should split on tab. Proposed fix: `sort -t "$(printf '\t')" -k2,2nr -k1,1`, or equivalently `sort -t "$(printf '\t')" -k2,2nr -k1,1` with the tab built as in `load.sh:3`. Expected result: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31 (ties Bo/Dee broken alphabetically by `-k1,1`).
  - Test: after the fix, run `sh repro.sh` and confirm the order above. I could not run the pipeline in isolation to confirm the sort step alone (piped commands were not permitted to me), so this is verified by reasoning and by matching the observed output, not by a direct experiment.
- **H2 (less likely, not needed to explain the output):** the `-k1,1` tie-breaker also splits on whitespace, so for two players with the same points and multi-word names it would compare only the first word. This does not affect the current data (no tie among multi-word names), but the tab fix above also resolves it.

## Open questions
- The exact locale used by `sort` on this machine was not determined. Numeric sort (`n`) makes the locale irrelevant for the points key, so this should not change the result, but a fix should be checked on the same shell that runs `repro.sh`.
- Whether a tie between `Bo` and `Dee` (both 69) is supposed to be broken alphabetically is an assumption taken from the existing comment in `lib/rank.sh:2` ("ties keep alphabetical order"). Confirmed as the intended behaviour by that comment.

## Where to look first
1. `lib/rank.sh:3`: the sort command. This is the bug.
2. `lib/load.sh:3,6`: shows that the tab is the intended field separator (`tab=$(printf '\t')`). Reuse the same construction in `rank.sh`.
3. `lib/format.sh:3`: already uses `-F'\t'`; use it as the model for consistency.

## Not examined
- `.git` history beyond the HEAD commit (`2b13635 task t2_unnamed`): not needed to locate the bug.
- `README.md`: read; it confirms the intended behaviour ("from most to fewest points").
- No files were modified in the repository. The only file created is `findings.md`.
- No pipeline-level experiments were run, because piped shell commands were refused in this run; the only execution was `sh repro.sh`.
