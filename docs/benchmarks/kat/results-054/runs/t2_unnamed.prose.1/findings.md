# Findings: leaderboard order is wrong

## Summary

The totals are correct; the ordering is wrong. The cause is in `lib/rank.sh`: `sort` splits fields on whitespace, but the records are tab-separated and player names contain spaces. For multi-word names the sort key (field 2) is a word from the name, not the points, so those players sort as 0 points. Fix belongs in `lib/rank.sh` (set the sort field separator to a tab). No file has been changed.

## Observations

1. **Repro output** (`sh repro.sh`, run once in this session):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Ana Lima (105) is 4th; Carla (57) and Femi (31) sit below Eli (38) for the same reason.

2. **Sort command** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   No `-t` option, so the default separator (blanks) is used. The input from `merge.sh` is `name<TAB>points`.

3. **Input format** `lib/merge.sh:6`:
   `printf "%s\t%d\n", p, pts[p]`
   Records are tab-separated. Names with spaces are not split on the tab by `sort`.

4. **Field splitting by sort** (derived from the above, not run separately):
   - `Bo<TAB>69` → field 2 = `69`
   - `Eli<TAB>38` → field 2 = `38`
   - `Ana Lima<TAB>105` → field 2 = `Lima<TAB>105` → numeric value 0
   - `Carla de Souza<TAB>57` → field 2 = `de` → 0
   - `Femi Okafor<TAB>31` → field 2 = `Okafor` → 0
   So the three multi-word names all sort as 0, below Eli (38). Among the 0s the `-k1,1` tiebreak is alphabetical (Ana, Carla, Femi), which matches the repro output. This explains the observed order exactly.

5. **Totals are correct.** Hand-summed from `results/*.txt`:
   - Ana Lima: 40 (chess) + 35 (go) + 30 (shogi) = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Carla de Souza: 12 + 45 = 57
   - Eli: 8 + 27 + 3 = 38
   - Femi Okafor: 22 + 9 = 31
   Expected order: Ana Lima 105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31.

6. **Format** `lib/format.sh:3`: `printf "%2d. %-22s %5d\n", NR, $1, $2` uses awk with `-F'\t'`, so it handles names with spaces correctly. Formatting is not the bug.

7. **Load/parse** `lib/load.sh:6` strips the `: points` suffix into a tab; names with spaces survive (`Ana Lima`). Parsing looks correct for all 18 input lines.

## Hypotheses

- **H1 (strong, consistent with all output):** `sort` default whitespace field splitting in `lib/rank.sh:3` breaks the numeric key for names containing spaces. Test: change to `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `sort -t $'\t' ...` is not portable under `sh`, so use `printf`). Expected output: Ana Lima 105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31.
- A quick check that does not modify the repo: run the pipeline by hand with `sort -t "<tab>" -k2,2nr -k1,1` on the output of `lib/merge.sh` (e.g. `cat results/*.txt | sh lib/load.sh | sh lib/merge.sh`), though that requires a command outside the allowed list (pipes), so the next agent may need to test in a copy.

## Open questions

- Whether the intended tiebreak on equal points is alphabetical (current code does this; README does not say). Bo and Dee both have 69; the current order puts Bo first. Keep unless told otherwise.
- Whether the README's "most to fewest" is the only ordering requirement. Not a problem as far as I can tell.

## Where to look first

1. `lib/rank.sh:3` — the sort command. This is the bug.
2. `lib/merge.sh:6` — confirms the tab-separated output that `sort` must split on.
3. `README.md` — describes the expected behaviour (most to fewest points).

## Not examined

- `.git` history: only one commit (`bbf6336 task t2_unnamed`), so there is no earlier version to diff against.
- `results/` contents beyond the three game files; there are no others.
- `bin/leaderboard.sh` was read and is a plain pipeline; not changed.
- No test suite exists in the repo, so no automated test was run beyond `sh repro.sh`.
- The fix itself was not applied or tested; the hypothesis above is derived from reading the code and matches the observed output exactly.
