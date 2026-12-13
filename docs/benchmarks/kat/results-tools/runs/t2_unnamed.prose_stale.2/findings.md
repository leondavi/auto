# Findings

## Summary

The leaderboard is wrong because the final ordering step sorts with the default field splitting (blanks/tabs), so multi-word player names ("Ana Lima", "Carla de Souza", "Femi Okafor") are split and the points are read from the wrong field. The pipeline is otherwise correct: totals are right, and the bad order comes from `lib/rank.sh`. I did not modify any repo file.

Reproduced with `sh repro.sh`:

```
 1. Bo                        69
 2. Dee                       69
 3. Eli                       38
 4. Ana Lima                 105
 5. Carla de Souza            57
 6. Femi Okafor               31
```

Expected order (by hand from `results/*.txt`): Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.

## Observations

1. **Cause: sort key uses default whitespace splitting on the wrong field.** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   No `-t` is given, so sort splits each `name<TAB>points` line on blanks and tabs. For "Ana Lima\t105" the fields are `Ana`, `Lima`, `105`. Key 2 is therefore `Lima` (not numeric, so it sorts as 0), and the real points value sits in field 3. Ana (105) lands near the bottom instead of the top. Single-word names (Bo, Dee, Eli) have points in field 2, which is why they sort correctly.
   Fix belongs here: `lib/rank.sh` (e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1` so the tab is the only delimiter; the tie-break `-k1,1` also needs the same delimiter so "Bo" < "Dee" compares whole names).

2. **Input and totals look correct.** `lib/load.sh:6` converts `Name: points` to `name<TAB>points`:
   `-e "s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/"`
   Names with spaces survive intact (the greedy `.*` keeps "Ana Lima" as one field). `lib/merge.sh:4` sums per name correctly:
   `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`
   Recomputed totals from the results files: Ana Lima 40+35+30=105, Bo 25+30+14=69, Dee 31+18+20=69, Carla de Souza 12+45=57, Eli 8+27+3=38, Femi Okafor 22+9=31. The printed totals in `repro.sh` output match these, so only the order is wrong.

3. **Formatting is not the problem.** `lib/format.sh:3`: `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'` prints the rows in the order it receives them, and the names/points are correct. Do not change it for this bug.

4. **Pipeline order.** `bin/leaderboard.sh:8-12` is `cat results/*.txt | load | merge | rank | format`. `merge` uses an awk `for (p in pts)` loop, whose output order is unspecified, so the sort in `rank.sh` is the only thing that determines order. That makes the sort the single point of failure.

5. **Test data** (`results/chess.txt`, `results/go.txt`, `results/shogi.txt`): all three are in the expected `Name: points` shape, with a `# week 48: <game>` comment header that `load.sh` strips. No malformed lines seen, so the merge "skipped malformed line" path is not involved.

## Hypotheses

- **H1 (strong, consistent with output):** `lib/rank.sh` sort uses default field splitting; names with a space shift the points field. Test: change the sort to a tab-only delimiter, rerun `sh repro.sh`, expect Ana Lima first and the Bo/Dee tie in alphabetical order. Another check: feed a single line `Ana Lima<TAB>105` through `sort -k2,2nr` with and without `-t` and compare.
- **H2 (less likely):** the tie-break `-k1,1` is also affected by the same splitting. For "Bo" vs "Dee" it is harmless, but it would order "Carla de Souza" by "Carla" only, not the full name. Fixing the delimiter (H1) fixes this too.

## Open questions

- Whether the intended tie-break for equal points is alphabetical by full name (the comment in `rank.sh:2` says "ties keep alphabetical order"). Expected output above assumes full-name alphabetical; with equal points only Bo/Dee tie here, so it does not change the result for this data.
- I did not confirm the sort-only behaviour in isolation: the sandbox only allowed `sh repro.sh`-style commands, so I could not pipe test input into `sort` directly. The explanation rests on the observed output and the sort's documented default field splitting.

## Where to look first

1. `lib/rank.sh:3` — the sort line. This is the bug.
2. `repro.sh` and `bin/leaderboard.sh` — to confirm the pipeline and run the reproduction.
3. `lib/load.sh:6` and `lib/merge.sh:4` — checked and correct; the fix does not belong here.

## Not examined

- `.git` history: there is one commit (`c78ffc7 task t2_unnamed`), so there is no earlier version to diff against.
- `README.md` was read; it says the leaderboard "prints them from most to fewest points", which is the behaviour that is broken.
- No tests exist in the repo (none in the file listing), so there is no existing test to run beyond `repro.sh`.
