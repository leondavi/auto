# Findings: leaderboard order is wrong

**Summary:** The per-player totals are correct; the bug is in the ranking step. `lib/rank.sh` sorts on whitespace-delimited fields, but the names contain spaces, so the sort key for multi-word names is the wrong field and their points are read as 0. Fix belongs in `lib/rank.sh` (tab-separated sort), not in merge or format.

## Observations

1. **Root cause candidate, strongly supported.** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   No `-t` is given, so sort splits fields on blanks. The input is `name<TAB>points`, so for `Ana Lima\t105` field 1 is `Ana`, field 2 is `Lima\t105`, and `-k2,2nr` numerically reads `Lima` as 0.
   Single-word names (`Bo`, `Dee`, `Eli`) still have their points in field 2, so they sort correctly. Multi-word names (`Ana Lima`, `Carla de Souza`, `Femi Okafor`) get key 0 and fall to the bottom, alphabetically.

2. **Current output (from `sh repro.sh`), matching the explanation exactly:**
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Points 69, 69, 38 sort correctly as numbers; 105, 57, 31 are out of place because their keys are 0.

3. **Totals are correct.** Hand-summed from `results/*.txt`:
   - Ana Lima: chess.txt:2 `Ana Lima: 40` + go.txt:2 `Ana Lima: 35` + shogi.txt:2 `Ana Lima: 30` = 105
   - Bo: chess.txt:3 `Bo: 25` + go.txt:3 `Bo: 30` + shogi.txt:3 `Bo: 14` = 69
   - Dee: chess.txt:5 `Dee: 31` + go.txt:4 `Dee: 18` + shogi.txt:5 `Dee: 20` = 69
   - Eli: chess.txt:6 `Eli: 8` + go.txt:5 `Eli: 27` + shogi.txt:6 `Eli: 3` = 38
   - Carla de Souza: chess.txt:4 `Carla de Souza: 12` + shogi.txt:4 `Carla de Souza: 45` = 57
   - Femi Okafor: chess.txt:7 `Femi Okafor: 22` + go.txt:6 `Femi Okafor: 9` = 31
   
   So `lib/merge.sh` and `lib/load.sh` produce correct sums for this data.

4. **Pipeline order.** `bin/leaderboard.sh:8-12` runs `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`. `merge.sh:6` emits players in awk `for (p in pts)` order, which is unspecified, so the final `sort` is the only thing that establishes ranking order. That makes `rank.sh` the sole place ordering is decided.

5. **`lib/format.sh:3` is not the problem.** `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'` uses tab as separator, so it correctly reads `name` and `points`. It assumes its input is already ordered (its comment says so), so it should not be changed to fix the order.

6. **Tab-separated fields elsewhere.** `lib/load.sh:6` and `lib/merge.sh:3-4` use tab consistently (`s/.../\1$tab\2/` and `-F'\t'`). Only `rank.sh` is inconsistent.

## Hypotheses

- **H1 (primary, high confidence):** Adding a tab field separator to the sort fixes it. Suggested change: `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `sort -t $'\t'` is not POSIX sh, so use the `printf` form, since the scripts are `#!/bin/sh`). Expected result: the order listed below.
  - Expected order by points desc, name asc on ties: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.
  - Test: `sh repro.sh` and check the rows match the expected order above. Also `printf 'Ana Lima\t105\nBo\t69\n' | sh lib/rank.sh` should put Ana Lima first.
- **H2 (less likely):** The sort's `-k1,1` tie-break would also be affected by blanks, but for ties on points the key is the whole name when `-t` is set, which is what we want. No separate fix needed.

## Open questions

- Whether the intended tie-break is alphabetical (as the comment in `rank.sh:2` says: "ties keep alphabetical order"). The code and comment agree on alphabetical, so this is assumed, not a question.
- Whether there are hidden characters (e.g. non-breaking spaces or trailing `\r`) in the results files. `load.sh` strips trailing whitespace, which would catch trailing spaces but I did not check bytes with a hex view. Given the observed output matches the field-split explanation exactly, this is unlikely to matter.
- Whether the `-k2,2nr` key with `-t` should also use `-s` or `-k1,1` differently: not needed for the reported data.

## Where to look first

1. `lib/rank.sh:3` — the sort command missing the tab separator. This is the fix site.
2. `bin/leaderboard.sh:8-12` — confirms the pipeline order and that `rank.sh` is the only ordering step.
3. `lib/merge.sh:6` — confirms unordered output from awk, so ranking depends entirely on `rank.sh`.

## Not examined

- `.git` history: I did not check whether `rank.sh` changed recently (`git log -p lib/rank.sh`), since the repo has a single commit (`170f4d1 task t2_unnamed`) and the cause is visible in the file.
- Byte-level contents of `results/*.txt` (hex dump): not needed, since totals match and output is explained by the sort.
- Test scripts: none exist in the repo; only `repro.sh` was run.
- No files in the repository were modified.
