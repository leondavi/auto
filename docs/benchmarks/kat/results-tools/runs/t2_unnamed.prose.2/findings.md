# Findings

## Summary

The point totals are correct; the ordering is wrong. `lib/rank.sh` sorts with `sort -k2,2nr -k1,1` on tab-separated input, but `sort`'s default field separator is whitespace, so any name containing a space (Ana Lima, Carla de Souza, Femi Okafor) is split and its sort key is a word from the name (e.g. "Lima") rather than its points. Those players get numeric key 0 and fall below Eli (38). The fix belongs in `lib/rank.sh` (set the tab separator), not in the merge or format stages.

## Observations

1. **Current output** (`sh repro.sh`):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Totals are right: Ana 40+35+30=105, Bo 25+30+14=69, Dee 31+18+20=69, Eli 8+27+3=38, Carla 12+45=57, Femi 22+9=31.

2. **The sort is the broken stage.** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   It has no `-t`, so fields split on blanks. Input line `Ana Lima<TAB>105` splits into `Ana`, `Lima`, `105`, so key 2 is `Lima` (numeric value 0). Same for `Carla de Souza<TAB>57` (key 2 = `de`, value 0) and `Femi Okafor<TAB>31` (key 2 = `Okafor`, value 0). `Bo<TAB>69`, `Dee<TAB>69`, `Eli<TAB>38` have no spaces, so they sort correctly. Result: 69, 69, 38, then the three zero-key players in alphabetical order (Ana, Carla, Femi). This matches the observed output exactly.

3. **Merge stage is correct.** `lib/merge.sh:4`:
   `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`
   It uses `-F'\t'`, so names with spaces stay intact, and the totals above are right. Its `END` loop `for (p in pts)` emits in unspecified order, which is harmless because `rank.sh` re-sorts, but it is also why the input order is not meaningful.

4. **Load stage is correct.** `lib/load.sh:6` converts `Name: points` to `name<TAB>points` and keeps spaces inside names. Confirmed on `results/*.txt`, which use `Name: points` with spaces in names.

5. **Format stage is only a renderer.** `lib/format.sh:3`:
   `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`
   It numbers by input order and does not reorder, so it shows the upstream sort faithfully. It is not the cause.

6. **Driver.** `bin/leaderboard.sh:8-12` pipes `cat results/*.txt | load | merge | rank | format`. Input files are `results/chess.txt`, `results/go.txt`, `results/shogi.txt`. Nothing else is involved.

7. **Spec.** `README.md:7-9` says the leaderboard prints "from most to fewest points", and `lib/rank.sh:2` says "ties keep alphabetical order". The observed output violates both.

## Hypotheses

- **H1 (primary, strongly supported):** Whitespace field splitting in `sort` on tab-delimited data with spaces in names. Evidence: the three misplaced players are exactly the three multi-word names, and their position is exactly what key-value-0 produces. To test, run the rank stage on merged data with `-t` set, e.g. edit `lib/rank.sh` to `sort -t "$(printf '\t')" -k2,2nr -k1,1` and rerun `sh repro.sh`. Expected: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.
- **H2 (ruled out):** Totals wrong due to a merge or load bug. The arithmetic above matches the merge output, so this is not the cause.
- **H3 (ruled out):** Formatting or numbering bug. `format.sh` does not sort.

## Open questions

- None that block the fix. I did not run the rank stage in isolation (piping needs commands outside the allowed list); I confirmed the cause by hand-tracing `sort`'s field splitting against the observed output, which matches exactly.
- Whether `sort` behaves differently under other locales (e.g. `LC_ALL`) for the `-k1,1` tie-break on names with accents. Not checked; the fix should not depend on it.

## Where to look first

1. `lib/rank.sh:3` — the sort command. Add an explicit tab separator (`-t` with a literal tab, e.g. `"$(printf '\t')"`, matching the pattern already used in `lib/load.sh:3`). Keep `-k2,2nr -k1,1` so ties remain alphabetical. Consider also `-k2,2nr -k1,1` ending the key at the field (already done).
2. `lib/merge.sh:4` and `lib/load.sh:6` — confirm they are not the target. They already use tab, so no change is expected.
3. `README.md:7-9` — spec for the ordering, to verify the fix against.

## Not examined

- `.git` history (`git log`, `git diff`): not needed; the repo is clean and the bug is visible in current files.
- `results/` beyond the three files: the glob `results/*.txt` lists only these three.
- Full `sort` locale behavior: see open questions.
- No file in the repository was modified.
