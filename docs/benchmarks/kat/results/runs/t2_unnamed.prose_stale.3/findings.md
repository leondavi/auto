# Findings: weekly leaderboard misordered

## Summary

The bug is in the sort step, `lib/rank.sh`. It sorts on the default whitespace-delimited field 2, but the data is tab-separated and names contain spaces. For any name with a space ("Ana Lima", "Carla de Souza", "Femi Okafor"), field 2 is the second word of the name, not the points, so that player's sort key becomes 0 and they land in the wrong place. Fixing `rank.sh` (use a tab field separator) should be enough. I did not edit any files.

## Observations

1. **Sort uses the wrong field separator (root cause).** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   No `-t` is given, so sort splits on blanks. Input line `Ana Lima<TAB>105` splits into fields `Ana`, `Lima<TAB>105`. Field 2 is `Lima\t105`, which numerically reads as 0.
   Affected players: "Ana Lima" (key "Lima" → 0), "Carla de Souza" (key "de" → 0), "Femi Okafor" (key "Okafor" → 0). Names without spaces (Bo, Dee, Eli) sort correctly.

2. **Current output matches the mechanism.** `sh repro.sh` prints:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Ana (105) is placed after Eli (38), which is consistent with her key being 0. Carla and Femi (also key 0) follow her, in alphabetical order by `-k1,1`. Bo and Dee (69 each) are correctly first, alphabetically tied.

3. **Totals are correct upstream.** Summing the `results/*.txt` files by hand gives: Ana Lima 40+35+30=105, Bo 25+30+14=69, Dee 31+18+20=69, Eli 8+27+3=38, Carla de Souza 12+45=57, Femi Okafor 22+9=31. This matches the merge output, so `load.sh` and `merge.sh` are producing the right totals. The problem is only ordering.

4. **Relevant data lines.** `results/chess.txt:2` `Ana Lima: 40`, `results/go.txt:2` `Ana Lima: 35`, `results/shogi.txt:2` `Ana Lima: 30`, `results/shogi.txt:4` `Carla de Souza: 45`, `results/chess.txt:4` `Carla de Souza: 12`. Names with spaces are present in the input, so the bug is triggered by normal data.

5. **Parsing is fine.** `lib/load.sh:5` (`s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/`) keeps the full name, spaces included, before the tab. The tab is what separates name from points, so `-t` with a tab is the right field separator for sort too.

6. **Merge output order is arbitrary but harmless.** `lib/merge.sh:6` `END { for (p in pts) printf ... }` emits players in awk hash order. This only matters if the sort is wrong, and it is why the bug can look random. Once the sort is fixed, this does not need changing.

## Hypotheses

- **H1 (main, strongly supported by the evidence above):** Changing `lib/rank.sh:3` to use a tab separator fixes the order. Test: `sh repro.sh` should then show Ana Lima first (105), then Carla de Souza (57), Eli (38), Femi Okafor (31), Bo (69) and Dee (69) placed by score. Expected order: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. The tie between Bo and Dee is alphabetical.
   Suggested fix: `sort -t "$(printf '\t')" -k2,2nr -k1,1`, or pass a literal tab. Note that the `-k1,1` tiebreak will also become the full name (with tab separator, field 1 is the whole name), which is the intended "ties keep alphabetical order" behaviour from the comment at `lib/rank.sh:2`.
- **H2 (not supported):** The sum in `merge.sh` is wrong. Ruled out by observation 3.
- **H3 (not supported):** `format.sh` mis-displays. The printed points and names are consistent with the sorted input.

## Open questions

- I could not run the fix, since I may not edit files, and my allowed commands did not include a way to pipe test input into `rank.sh` on its own. The diagnosis rests on tracing the sort semantics and on the repro output, which matches the predicted wrong order exactly. The next agent should confirm H1 after the fix by running `sh repro.sh`.
- The comment at `lib/rank.sh:2` says "ties keep alphabetical order". With the default separator, `-k1,1` compares only the first word of the name, so "Ana Lima" and "Ana Maria" would be tied on their first word. The tab-separator fix also resolves this, but it is worth checking that intent.
- Whether the locale affects `sort` ordering was not checked. Under a non-C locale, uppercase/lowercase or accented names may sort differently from what is expected. This is not the reported bug.

## Where to look first

- `lib/rank.sh:3`: the sort command. This is where the fix belongs. Add a tab field separator.
- `lib/rank.sh:2`: the comment stating the intended ordering (most points first, ties alphabetical). Use it to check the fix's intent.
- `lib/merge.sh:3-6`: the aggregation. Known to be correct, but it is where the unordered output originates.
- `results/*.txt`: the input data, to confirm the totals listed above.

## Not examined

- `git log` / history beyond the single commit `249622d task t2_unnamed`. The history was not inspected for an earlier, different version of `rank.sh`.
- `README.md` was read, and it states the intended behaviour (most to fewest points). I did not look at any tests; the repository has none.
- Locale and `sort` implementation differences (BSD sort on macOS versus GNU sort). The repro output shows the behaviour on this machine, which is what matters here. The fix should be checked on this machine.
