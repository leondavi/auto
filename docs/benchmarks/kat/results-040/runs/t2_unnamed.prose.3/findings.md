# Findings: leaderboard ordering bug

## Summary
The point totals are correct; the ordering is wrong. `lib/rank.sh` sorts on whitespace-separated fields, but the input is tab-separated and player names contain spaces. For any multi-word name, the sort key becomes the second word of the name, which is non-numeric, so it counts as 0. The fix belongs in `lib/rank.sh`.

## Observations
1. **Cause, `lib/rank.sh:3`:** `sort -k2,2nr -k1,1`
   - No field separator is given, so sort splits on blanks (spaces and tabs). For `Ana Lima\t105` the fields are `Ana`, `Lima`, `105`. `-k2,2` therefore sorts on `Lima`, not on the points.
   - `-n` on a non-numeric string gives 0. Multi-word names (Ana Lima, Carla de Souza, Femi Okafor) all get key 0 and fall to the alphabetical tiebreak. Single-word names (Bo, Dee, Eli) are sorted correctly by points.
   - The current output fits this exactly: `Bo 69`, `Dee 69`, `Eli 38` (keys 69, 69, 38), then `Ana Lima 105`, `Carla de Souza 57`, `Femi Okafor 31` (all key 0, alphabetical: Ana, Carla, Femi).
2. **Totals are correct, `lib/merge.sh:4-6`:** `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }` with `awk -F'\t'`. The tab separator is handled correctly here. Hand-summed totals match the output: Ana 105 (40+35+30), Bo 69 (25+30+14), Dee 69 (31+18+20), Carla 57 (12+45), Eli 38 (8+27+3), Femi 31 (22+9). No malformed lines are reported.
3. **Format, `lib/format.sh:3`:** `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. This uses tab correctly and prints in input order, so it is not the cause.
4. **Input, `lib/load.sh:6`:** the sed rewrites `Name: points` to `name<TAB>points`. The tab is written correctly. Names keep their internal spaces.
5. **Pipeline, `bin/leaderboard.sh:8-12`:** `cat results/*.txt | load | merge | rank | format`. No problem seen.
6. **Expected vs. actual (from `sh repro.sh`):** actual order is Bo 69, Dee 69, Eli 38, Ana Lima 105, Carla de Souza 57, Femi Okafor 31. Expected order is Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.

## Hypotheses
- **Primary (strongly supported by the output):** `rank.sh` needs an explicit tab field separator, such as `sort -t "$(printf '\t')" -k2,2nr -k1,1`. Then field 2 is the points column for every name. Alternative: `sort -t$'\t'` if the shell supports it. `sh` is POSIX, so use `printf`. Test: run the pipeline up to merge, pipe into the fixed sort, and confirm Ana Lima is first with 105.
- Expected tie order after the fix: Bo and Dee are both 69. The alphabetical tiebreak (`-k1,1`) gives Bo before Dee. That is the existing intent per the comment "ties keep alphabetical order".

## Open questions
- Should the tiebreak be alphabetical by full name? With `-t '\t' -k1,1`, sort compares the whole name field. This is the intent, but it has not been verified against a fixed version.
- Are there other inputs with a tab-free layout, for example a name containing a tab? Not seen in the three result files.

## Where to look first
- `lib/rank.sh:3`: the sort command. This is the fix location.
- `lib/merge.sh:4-6` and `lib/format.sh:3`: confirm they are not involved (they are correct).

## Not examined
- `.git` history: not checked for a recent change that introduced the sort line. Not needed to locate the bug.
- Locale effects on `sort`: the environment locale was not checked. Under some locales, alphabetical tiebreaks can differ. This does not explain the reported bug.
- No files were modified in the repository. `repro.sh` was run once (read-only).
