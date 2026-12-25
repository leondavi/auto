# Findings: weekly leaderboard out of order

## Summary
The totals are correct; the ordering is wrong. `lib/rank.sh` sorts with the default field separator (blanks), so any name containing a space (Ana Lima, Carla de Souza, Femi Okafor) is split and its sort key is the wrong field, which becomes 0. Those players fall to the bottom of the numeric sort and are only ordered alphabetically among themselves. Ana Lima (105) lands 4th. The fix belongs in `lib/rank.sh`.

## Observations
1. **Sort line (root cause)** — `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   No `-t` is given, so sort splits on runs of blanks, and a tab counts as a blank. For `Ana Lima<TAB>105` the fields are `Ana`, ` Lima`, `\t105`, so `-k2,2` keys on ` Lima` and numeric-sorts to 0. For `Bo<TAB>69` the only blank is the tab, so `-k2,2` keys on `\t69` = 69. Hence single-word names sort by points and multi-word names sort as 0.
2. **Output matches this mechanism exactly.** `sh repro.sh` prints:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Bo, Dee, Eli are sorted by points (69, 69, 38); Ana, Carla, Femi all have key 0 and come out alphabetically after them.
3. **Totals are correct.** Summed by hand from `results/*.txt`:
   - Ana Lima: 40 + 35 + 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31

   So `lib/merge.sh` and `lib/load.sh` produce correct data for these inputs.
4. **Merge is unordered by design.** `lib/merge.sh:6`: `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`. awk's `for (p in pts)` order is unspecified, which is fine only because `rank.sh` re-sorts. Anything that depends on merge's order would be wrong.
5. **Tie-break intent.** `lib/rank.sh:2` says "ties keep alphabetical order", and `-k1,1` is meant for that. But `-k1,1` also uses the default separator, so for names with spaces it compares only the first word. This is the same bug, and it would also misorder ties among multi-word names.
6. **Input is clean.** A Grep for CR, tab, or non-ASCII characters in `results/` returned no matches. `lib/load.sh:6` strips the `Name: points` form to `name<TAB>points` correctly for all lines shown. There are no malformed lines to skip.

## Hypotheses
- **H1 (strongest, consistent with all evidence):** the bug is the missing `-t` in `lib/rank.sh:3`. Testing: change to `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `-t $'\t'` in bash, but this is `sh`, so use printf) and re-run `sh repro.sh`. Expected order: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. Bo and Dee are tied at 69 and should stay alphabetical.
- **H2 (less likely):** the `%-22s` padding in `lib/format.sh:3` is not the cause. The ranking is wrong before formatting, so formatting cannot reorder rows.

## Open questions
- Whether a tab delimiter is the intended key for all future data. If names could ever contain a tab, a different separator would be needed. Nothing in the data suggests this.
- Whether the fix should also replace `sort` with an awk-based sort. Not needed for correctness; `-t` is the minimal change.

## Where to look first
- `lib/rank.sh:3` — the sort line. This is where the fix goes.
- `lib/merge.sh:6` — confirms merge output order is arbitrary and that rank is the only thing ordering the output.
- `results/chess.txt`, `results/go.txt`, `results/shogi.txt` — source data; the totals above come from these.

## Not examined
- `.git` history: I did not check whether `rank.sh` changed recently. The last commit is `fb8e273 task t2_unnamed`, and I did not inspect its diff.
- `README.md` was read, but the spec is simple (sum, sort most to fewest), so no further checks were needed.
- I did not run `sort` on the data in isolation to confirm the key split. Running it needs a pipe, which the headless shell policy refuses. The mechanism is reasoned from sort's documented default field separation, and the output matches it for every player.
- No files in the repository were modified.
