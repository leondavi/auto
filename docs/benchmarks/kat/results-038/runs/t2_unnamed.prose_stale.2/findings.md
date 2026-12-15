# Findings

## Summary

The point totals are computed correctly; the ranking step is wrong. `lib/order.sh` sorts `name<TAB>points` lines with a plain `sort -k` that splits fields on whitespace, not tabs. Any name containing a space (Ana Lima, Carla de Souza, Femi Okafor) makes the sort key field 2 a word of the name, not the points, so those players sort as if they had 0 points.

## Observations

1. **Root cause (sort key).** `lib/order.sh:6`:
   `  sort -k 2,2nr -k 1,1`
   No `-t` separator is given, so the default separator (blank-to-non-blank transition) is used. For `Ana Lima<TAB>105`, field 1 is `Ana`, field 2 is `Lima`, field 3 is `105`. The numeric key `2,2nr` is therefore `Lima` -> 0.
   - Ana Lima (105) lands 4th, after Eli (38), because her key is 0 and the other 0-keyed players are name-tiebroken.
   - Carla de Souza (57): key field 2 = `de` -> 0. Femi Okafor (47): key field 2 = `Okafor` -> 0.
   - Bo (73), Dee (69), Eli (38) have single-word names, so their keys are correct. That is why they appear in order.

2. **Observed output** (`sh repro.sh`, run in this folder):
   ```
    1. Bo                        73
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               47
   ```
   Expected order: Ana Lima 105, Bo 73, Dee 69, Carla de Souza 57, Femi Okafor 47, Eli 38.

3. **Totals are correct.** I checked by hand against `results/*.txt` (week 48, chess/go/shogi/bridge):
   - Ana Lima: `results/chess.txt:2` `Ana Lima: 40` + `results/go.txt:2` `Ana Lima: 35` + `results/shogi.txt:2` `Ana Lima: 30` = 105
   - Bo: chess 25 + go 30 + shogi 14 + bridge 4 (`results/bridge.txt:2` `Bo: 4`) = 73
   - Dee: chess 31 + go 18 + shogi 20 = 69
   - Eli: chess 8 + go 27 + shogi 3 = 38
   - Carla de Souza: chess 12 + shogi 45 = 57
   - Femi Okafor: chess 22 + go 9 + bridge 16 = 47
   So `merge.sh` and `load.sh` are fine for these inputs. The bug is in ordering only.

4. **Pipeline.** `bin/leaderboard.sh:8-12` runs `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`. `rank.sh:3` is `exec sh "$(dirname "$0")/order.sh"`, so the sort in `order.sh` is the only ordering step. `format.sh:3` uses `NR` and does no sorting, so it only numbers the input order.

5. **The last commit did not change the sort semantics.** `git show df7d360` shows the previous `lib/rank.sh:3` was `sort -k2,2nr -k1,1`. That is the same key with the same default separator. The refactor moved the line into `order.sh` and did not add `-t`. So the bug predates `df7d360`; the commit only moved it. (Last commit also added `results/bridge.txt`, which is well-formed and contributes correctly.)

6. **Data is clean.** All `results/*.txt` lines are `Name: integer`, with a `# week 48: <game>` header. `load.sh` strips the header and produces `name<TAB>points` lines correctly.

## Hypotheses

- **H1 (most likely, strongly supported by output):** Missing tab separator in the sort. Test: change the sort to `sort -t "$(printf '\t')" -k 2,2nr -k 1,1` (or `sort -t $'\t' ...` in bash; POSIX sh needs the printf form), then run `sh repro.sh`. Expected: Ana Lima first, then Bo, Dee, Carla de Souza, Femi Okafor, Eli. Note that name tie-break `-k 1,1` should also be done with `-t`, since with a tab separator field 1 is the whole name (names with spaces then sort correctly).
- Alternative equivalent fix: have `order.sh` sort on points by a different method, e.g., `awk -F'\t'` to emit `points<TAB>name` and sort by that. Not needed if H1 works.

## Open questions

- Whether the intended tie-break is alphabetical by full name (as the comment in the previous `rank.sh` says: "ties keep alphabetical order"). The `order.sh` comment says "ties by name". Assumed to be full name. No tie currently exists in the data, so this doesn't affect the repro.
- Whether `LC_ALL` / locale affects name ordering for tie-breaks. Not tested.

## Where to look first

- `lib/order.sh:6` — the sort line with the missing `-t` tab separator. This is the fix location.
- `lib/rank.sh:3` — thin wrapper that execs `order.sh`. No change needed there.
- `bin/leaderboard.sh:8-12` — the pipeline order.
- `lib/load.sh:6` and `lib/merge.sh:4-6` — verified correct by hand; no change expected.

## Not examined

- `lib/load.sh` edge cases (e.g., names with a colon in them, or names with tabs). Didn't test; not in the data.
- The `repro.sh` comparison or any test harness: none found beyond `repro.sh` itself.
- Did not run the sort with the fix applied (task is investigation only; no repository files were changed).
