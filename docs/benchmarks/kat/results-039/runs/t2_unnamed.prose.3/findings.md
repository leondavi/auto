# Findings: leaderboard ranking bug

**Summary:** The totals are correct (Ana Lima 105, Bo 69, Dee 69, Eli 38, Carla de Souza 57, Femi Okafor 31; I checked them by hand against `results/*.txt`). The bug is in the ordering step: `lib/rank.sh` sorts by whitespace-delimited field 2, but player names contain spaces, so for multi-word names field 2 is a name fragment ("Lima", "de", "Okafor"), not the points. Those names sort as 0 and fall to the bottom in alphabetical order.

## Observations

1. **Root cause, `lib/rank.sh:3`:** `sort -k2,2nr -k1,1`
   - No field separator is given (`-t`), so sort uses blank-to-nonblank transitions. Names with a space split into several fields.
   - For "Bo\t69" field 2 is `69`. For "Ana Lima\t105" field 2 is `Lima`. Numeric sort of `Lima` gives 0.
   - Observed effect: `Bo 69`, `Dee 69`, `Eli 38` (single-word names, correct relative order) come first, then `Ana Lima 105`, `Carla de Souza 57`, `Femi Okafor 31` (all treated as 0, ordered by `-k1,1`, which is alphabetical by full name). This matches the repro output exactly.

2. **Input format, `lib/merge.sh:6`:** `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   - Output is `name<TAB>points`, so the name field can contain spaces. This is the format `rank.sh` must handle. The tab separator is the reliable delimiter.

3. **Parsing is fine, `lib/load.sh:6`:** `s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/`
   - Keeps full names with spaces and emits a tab before the points. Not the cause.

4. **Pipeline, `bin/leaderboard.sh:8-12`:** `cat "$dir"/*.txt | load | merge | rank | format`. All stages run in order; nothing is skipped (merge prints no "skipped malformed line" warnings in the repro).

5. **Format, `lib/format.sh:3`:** `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. Uses tab as separator and prints rank by line number. Correct given sorted input.

## Hypotheses

- **Most likely (strongly supported by the output):** the fix belongs in `lib/rank.sh`. Use a tab separator for the sort, and sort by points then name. Example: `sort -t "$(printf '\t')" -k2,2nr -k1,1`. Test: `sh repro.sh` should show Ana Lima 105 at rank 1, then Bo and Dee (69, alphabetical), Eli 38, Carla de Souza 57 (so the full order is Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31).
- Note: the expected order `Carla 57` before `Eli 38` is different from the current output; the current output places Eli at rank 3 only because of the field bug.

## Open questions

- None about the cause. The ordering expected for ties (Bo and Dee both 69) follows the comment in `lib/rank.sh:2` ("ties keep alphabetical order").
- I did not confirm whether the locale affects `sort` with tabs. The next agent should check the output after the change.

## Where to look first

1. `lib/rank.sh:3`: the only line that needs changing for the reported bug.
2. `repro.sh` and `bin/leaderboard.sh`: to re-run after the fix.
3. `README.md:8-9`: states the intended behavior (most to fewest points).

## Not examined

- `.git` history: I did not check whether `rank.sh` changed recently. The last commit is "task t2_unnamed".
- `results/*.txt` were read in full (small files); no malformed lines were seen, so I did not check edge cases such as trailing spaces or non-ASCII names.
- No files in the repository were changed.
