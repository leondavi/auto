# Findings: leaderboard order is wrong

## Summary

The totals are correct; the ordering is wrong. `lib/order.sh` sorts `name<TAB>points` lines with `sort -k 2,2nr -k 1,1` and no `-t` separator. `sort` splits fields on blanks by default, so for any name containing a space the sort key is the second word of the name, not the points. Ana Lima (105) lands 4th because her sort key is the word "Lima", which numerically is 0. The same defect was present before the last commit, which copied the sort key unchanged.

## Observations

1. **Output of `sh repro.sh`** (current behaviour):
   ```
    1. Bo                        73
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               47
   ```
   Totals are right: Ana Lima = 40 (chess) + 35 (go) + 30 (shogi) = 105. Bo = 25+30+14+4 = 73. Dee = 31+18+20 = 69. Eli = 8+27+3 = 38. Carla = 12+45 = 57. Femi = 22+9+16 = 47.

2. **The sort key** — `lib/order.sh:6`:
   ```
     sort -k 2,2nr -k 1,1
   ```
   No `-t` option is given. The default field separator is blanks, so "Ana Lima<TAB>105" splits into fields `Ana`, `Lima`, `105`. Field 2 is `Lima`.

3. **Why the order comes out this way.** Under field-2 numeric sort:
   - Bo → `73`, Dee → `69`, Eli → `38` (single-word names, field 2 is the points, so they sort correctly).
   - Ana Lima → `Lima` → 0, Carla de Souza → `de` → 0, Femi Okafor → `Okafor` → 0 (multi-word names, key is 0).
   - The three zeros are then tie-broken by `-k 1,1` (name, ascending): "Ana Lima" < "Carla de Souza" < "Femi Okafor".
   This reproduces the observed output exactly.

4. **The pipeline is wired correctly up to the sort.** `bin/leaderboard.sh:8-12` runs `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`. `lib/merge.sh:6` prints `printf "%s\t%d\n", p, pts[p]`, so the data arriving at the sort is tab-separated, as the sort expects. `lib/format.sh:3` prints `NR`, so it relies on the sort having already ordered the lines.

5. **Last commit** `946f523` ("Move ordering into lib/order.sh; add bridge results"). `lib/rank.sh` previously was (`git show 946f523 -- lib/rank.sh`):
   ```
   -sort -k2,2nr -k1,1
   +exec sh "$(dirname "$0")/order.sh"
   ```
   The old `rank.sh` had the same key with no `-t`, so the bug predates the commit. The commit moved it, it did not introduce it. The new `order.sh:6` is the same `sort -k 2,2nr -k 1,1`. The bridge results it added (`results/bridge.txt`) also raised Femi Okafor's total by 16 (31 → 47), which is a separate and correct change.

6. **Comment/doc mismatch.** `lib/order.sh:4` says `by_points: "name<TAB>points" lines, most points first, ties by name.` The code does not implement the tab-separated key the comment describes. The README (`README.md:7-9`) says the leaderboard "prints them from most to fewest points", which is the behaviour that is broken.

7. **Unrelated but noted:** `lib/merge.sh` builds `pts` with `for (p in pts)`, which iterates in an unspecified order. That is harmless here because the sort follows, but it is a second reason the output could vary if the sort were ever removed.

## Hypotheses

- **H1 (strong, consistent with all observed output):** the fix is to make `sort` split on tab, e.g. `sort -t "$(printf '\t')" -k 2,2nr -k 1,1` (or `sort -t $'\t'`, but the script is `#!/bin/sh`, so `printf` form is safer). Expected: Ana Lima 105, Bo 73, Dee 69, Carla 57, Femi 47, Eli 38.
  - Test: `printf 'Ana Lima\t105\nBo\t73\n' | sh lib/order.sh` should put Ana Lima first once the fix is in. Currently it puts Bo first.
  - Test with the current code: `printf 'Ana Lima\t105\nBo\t73\n' | sh lib/order.sh` gives Bo first, confirming the bug in isolation. (Not run; reasoned from the sort semantics above. The full `sh repro.sh` output does match the prediction.)
- **H2 (less likely):** the tie-break `-k 1,1` also needs to respect tab; if names contain tabs or the key is changed, `-k 1,1` should also be checked. Not observed in the data.

## Open questions

- I did not run `sort` in isolation to confirm the `printf | sh lib/order.sh` behaviour, because the restricted shell rules only allow `sh repro.sh`, `sh bin/*`, `sh lib/*`, and `awk`. Running `sh lib/order.sh` with piped input would need a pipe, which was refused, so this is inferred from the sort rules and from the full repro output.
- Whether the fix should also let ties be broken by something other than name (no spec in the repo says so).
- Whether `results/bridge.txt` is meant to be included at all (it contains `Femi Okafor: 16` and `Bo: 4` and has no `week` heading mismatch I could see). The totals in the current output include it.

## Where to look first

1. `lib/order.sh:6` — the sort. This is the defect. Add a tab separator (`-t`) so field 2 is the points column.
2. `lib/rank.sh` — now only `exec`s `order.sh`; no change needed, but it is the entry point to verify.
3. `bin/leaderboard.sh:8-12` — confirms the stage order. Do not change unless the fix needs a different separator on the way in.
4. `lib/merge.sh:6` — confirms the tab-separated format fed into the sort. Also iterates a hash (unordered), which is harmless once the sort is correct.

## Not examined

- `lib/load.sh` in detail: I read it, and it normalises `Name: points` to `name<TAB>points`, so it is what produces the tab that the sort must split on. Its regex was not tested against edge cases such as a name containing `:`.
- `.git` history beyond the last commit and `git show` of `order.sh`. I did not look for earlier fixes or tests.
- No test suite was found in the file listing, so there is no automated check beyond `repro.sh`.
- `results/*.txt` headers and other comment lines were not checked for anything beyond the parsing in `load.sh`.
