# Findings: leaderboard shows wrong order

## Summary
The point totals are correct. The bug is in the ordering step: `lib/rank.sh` sorts with plain `sort`, which splits fields on whitespace, so any player name containing a space (Ana Lima, Carla de Souza, Femi Okafor) is sorted on the wrong field and gets key 0. The fix belongs in `lib/rank.sh`, not in merge or format.

## Observations (most important first)

1. **Root cause, `lib/rank.sh:3`:**
   `sort -k2,2nr -k1,1`
   No field separator is given, so sort uses default whitespace-based fields. Input lines are `name<TAB>points` (produced by `lib/merge.sh` via `printf "%s\t%d\n"`). For `Ana Lima<TAB>105`, sort sees fields `Ana`, ` Lima`, `\t105`. `-k2,2` therefore keys on ` Lima`, which numerically is 0. For `Bo<TAB>69` the key is `\t69` → 69, which is why single-word names sort correctly.

2. **Output matches this mechanism exactly** (`sh repro.sh`):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Keys: Bo 69, Dee 69, Eli 38 are ordered by real points. Ana Lima, Carla de Souza, Femi Okafor all have key 0 and fall to the bottom, ordered alphabetically by `-k1,1` (Ana, Carla, Femi). Ana lands 4th between Eli and Carla because Eli (38) > 0.

3. **Totals are correct** (summed from `results/*.txt` by hand):
   - Ana Lima: 40 + 35 + 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Carla de Souza: 12 + 45 = 57
   - Eli: 8 + 27 + 3 = 38
   - Femi Okafor: 22 + 9 = 31

   Expected correct output: Ana Lima 105, Bo 69, Dee 69 (tie, alphabetical), Carla de Souza 57, Eli 38, Femi Okafor 31.

4. **Pipeline order** (`bin/leaderboard.sh:8-12`): `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`. `lib/merge.sh` and `lib/format.sh` look correct. `lib/format.sh:3` uses `%-22s`, so the name column is fine.

5. **`lib/load.sh:6`** keeps names with internal spaces intact (`\(.*[^[:space:]]\)` capture), so the tab-separated name field is correct going into rank.

## Hypotheses
- **H1 (strong, consistent with all output):** the sort key bug above. Test: change the sort to use an explicit tab separator, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1`, and rerun `sh repro.sh`. Expected: Ana Lima 105 first, Bo and Dee next (tie, alphabetical), then Carla, Eli, Femi.
- Fix sketch for the next agent: in `lib/rank.sh`, define `tab=$(printf '\t')` and use `sort -t "$tab" -k2,2nr -k1,1`. Note `-k1,1` also needs `-t` to compare the whole name (with spaces) rather than just the first word; with `-t` set, that is handled.

## Open questions
- None significant. I did not run the modified sort to confirm the fix (no file changes allowed in this task).
- Tie-break for equal points (Bo and Dee, both 69) is alphabetical by the existing `-k1,1`; confirm that is the desired rule (README says "ties" are not specified; `rank.sh:2` comment says ties keep alphabetical order).

## Where to look first
- `lib/rank.sh:3`: the sort command. This is the fix location.
- `lib/merge.sh:6`: confirm output is `name\tpoints` (tab-separated), which the fix depends on.
- `README.md:8-9`: spec says sum across games and sort most to fewest; no tie rule stated.

## Not examined
- `bin/leaderboard.sh` beyond reading its pipeline; no changes needed there.
- Whether `sort` on the host macOS version has different default field handling; the observed output already matches the whitespace-split explanation, so I did not test further.
- No git history inspection (single commit `1b17dca task t2_unnamed`).
- I did not run any command other than `sh repro.sh`; all other evidence came from reading files.
