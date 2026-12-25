# Findings

**Summary:** The bug is very likely in `lib/rank.sh`. `sort` splits fields on blanks, not tabs, so names that contain spaces shift the points column and sort wrongly. I read the code and ran the repro. I did not run `rank.sh` on its own to confirm.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - There is no `-t` option, so `sort` treats the transition from non-blank to blank as the field separator. It does not use the tab.
   - For a single-word name like `Bo<TAB>69`, field 2 is the whole points value (after the tab), so sorting works.
   - For `Ana Lima<TAB>105`, field 1 is `Ana` and field 2 is `Lima<TAB>105`. That is not numeric, so it counts as 0.
   - The names that sort wrongly in the repro are exactly the ones with spaces: Ana Lima, Carla de Souza and Femi Okafor.
2. `sh repro.sh` output (this is the bug):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   - Ana Lima (105) and Carla de Souza (57) sit below Eli (38), so the order is wrong.
   - The order does not even match the stated rule: Carla's 57 is above Femi's 31 but below Eli's 38, so only the single-word names are sorted by points.
3. `lib/load.sh:6` emits `name<TAB>points` correctly, and names with spaces survive. The regex `\(.*[^[:space:]]\)` keeps internal spaces.
4. `lib/merge.sh:3` uses `awk -F'\t'`, so it handles spaced names correctly. The totals shown look plausible, but I did not check them against the raw files.
5. `lib/format.sh:3` uses `awk -F'\t'`, so it is fine. It numbers lines in input order (`NR`).
6. `bin/leaderboard.sh:8-12` is the pipeline: `cat results/*.txt | load | merge | rank | format`.

## Hypotheses
- **Fix:** add the tab separator to the sort: `sort -t "$(printf '\t')" -k2,2nr -k1,1`. POSIX `sh` has no `$'\t'`, so use `printf`.
- **Test:** run `sh repro.sh`. Expected order: Ana Lima 105, then Bo 69 and Dee 69 (tie, alphabetical), Carla 57, Eli 38, Femi 31.
- The tie rule in the comment (`ties keep alphabetical order`) should still hold with `-k1,1`.
- Setting `LC_ALL=C` may also help make the name ordering deterministic. That is optional.

## Open questions
- I did not check the raw `results/*.txt` files for oddities such as duplicate spellings of a name, case differences, or trailing spaces. Merge totals could be wrong for other reasons.
- Ana's 105 in the output matches the report, so merge looks correct for her.
- I did not check whether the `merge:` stderr "skipped malformed line" message fires on any input. The repro showed none.

## Where to look first
- `lib/rank.sh:3`: the one-line fix goes here.
- `results/*.txt`: a quick check that all input lines parse. Only needed if the fix changes the order but the totals still look off.

## Not examined
- `README.md` and the git history, because the cause was already clear from the code.
- The `results/*.txt` contents, as noted above.
