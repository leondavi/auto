# Findings

## Summary
The point totals are correct; the bug is in the ordering step. `lib/order.sh` sorts the `name<TAB>points` lines with plain `sort -k 2,2nr`, which splits on whitespace rather than tab. Any player whose name contains a space (Ana Lima, Carla de Souza, Femi Okafor) gets their sort key taken from the second word of the name, not from their points, so they land in the wrong place. Ana (105) is shown 4th.

## Observations
Pipeline (`bin/leaderboard.sh:8-12`): `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`. `rank.sh` just execs `lib/order.sh`.

1. `lib/order.sh:6`: `  sort -k 2,2nr -k 1,1`
   - No `-t` option, so sort's default field separator (blank-to-non-blank transition) applies. For `Ana Lima<TAB>105`, field 2 is `Lima`, which numerically is 0. For `Bo<TAB>73`, field 2 is `73`. So names with spaces are keyed as 0 and fall among zero-point rows, sorted by name.
   - Matches the output: Bo 73, Dee 69, Eli 38 (keys 73/69/38), then Ana Lima, Carla de Souza, Femi Okafor (keys 0, tie-broken by name, alphabetical: Ana < Carla < Femi). Ana's 105 is ignored.
2. `lib/order.sh:2` comment says ordering is "most points first, ties by name", and `:4` says `"name<TAB>points" lines`. The code does not honour the tab separator it describes.
3. `lib/merge.sh:4`: `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }` uses `-F'\t'`, so merge is tab-aware and correctly keeps full names. The totals are correct.
4. Verified by hand from `results/*.txt`:
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105
   - Bo: 25 + 30 + 14 + bridge 4 = 73
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 + 16 = 47
   These match the merge/format output exactly, so load/merge/format are not the cause.
5. `lib/format.sh:3`: `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. Tab-aware and fine; it only numbers lines in the order received.
6. `lib/load.sh:6`: strips comments and blank lines, and converts `Name: points` to tab-separated. Names with spaces survive intact.

## Hypotheses
- **Primary (strongly supported by the arithmetic above):** the `sort` in `lib/order.sh:6` needs a tab field separator: `sort -t "$(printf '\t')" -k 2,2nr -k 1,1` (or `-t $'\t'` is not POSIX sh, so use the printf form since scripts are `#!/bin/sh`). Test: rerun `sh repro.sh`. Expected order: 1. Ana Lima 105, 2. Bo 73, 3. Dee 69, 4. Carla de Souza 57, 5. Femi Okafor 47, 6. Eli 38.
- Secondary check: `sort -k 2,2nr` with a tab separator still treats the key as numeric on field 2, which is the points column. Ties by name fall through to `-k 1,1`.

## Open questions
- Whether anything else depends on `by_points` being whitespace-split (no other callers seen, but I did not grep the whole repo for `by_points` or `order.sh`).
- Git history: the most recent commit "Move ordering into lib/order.sh; add bridge results" is probably where the ordering moved. I did not inspect the diff, so I cannot say whether the sort worked before the move or whether the bridge file introduced the issue. The `sort` line itself is the likely culprit either way.
- I did not run the sort in isolation, because piping and redirection were outside the allowed commands. The conclusion rests on reading the code plus matching the observed output.

## Where to look first
1. `lib/order.sh:6`: the `sort` invocation. This is the bug.
2. `lib/order.sh:2-4`: the comments describe tab-separated input, which the sort does not honour.
3. `bin/leaderboard.sh:11` and `lib/rank.sh:3`: confirm that `order.sh` is the ordering stage in the pipeline.

## Not examined
- `git show 7ada900` / `git log -p`: not run, since git was not in the allowed command list. Useful to see what changed in the ordering move.
- Other files in `.git/`: not relevant to the runtime behaviour.
- `results/bridge.txt` was read, but only to confirm the totals; it has no malformed lines.
