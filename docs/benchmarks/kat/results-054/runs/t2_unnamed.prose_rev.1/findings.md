# Findings

**Summary:** The bug is in `lib/rank.sh`: `sort` splits fields on whitespace, not on tab, so for multi-word names the "points" key is wrong. Fix belongs in that one line. Not run-tested after a fix (I changed no files).

## Observations
- `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
  No `-t`, so sort's default field separator is blank-to-nonblank transitions (spaces AND tabs). Input lines are `name<TAB>points`.
  - `Bo<TAB>69`: field 2 = `<TAB>69`, which parses as 69. This is fine.
  - `Ana Lima<TAB>105`: field 1 = `Ana`, field 2 = ` Lima<TAB>105`, which parses numerically as 0. So Ana sorts as 0 points.
- `sh repro.sh` output (matches the theory):
  ```
   1. Bo 69
   2. Dee 69
   3. Eli 38
   4. Ana Lima 105
   5. Carla de Souza 57
   6. Femi Okafor 31
  ```
  Single-word names come first, ordered correctly by points. The multi-word names (Ana Lima, Carla de Souza, Femi Okafor) come after, all treated as 0 points and tied. They then fall back to the `-k1,1` tiebreak, which is alphabetical, and that is the order they appear in.
- `lib/merge.sh:4`: `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`
  Uses `-F'\t'`, so it handles multi-word names correctly. Its output order is awk's arbitrary `for (p in pts)` order, which is why rank.sh must sort properly.
- `lib/format.sh:3`: `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'` is fine (tab-aware).
- `lib/load.sh:4-6` is the sed that converts `Name: points` to `name<TAB>points`. The output of the later stages shows it handles multi-word names correctly. I did not test its edge cases.
- `bin/leaderboard.sh:8-12` pipeline: `cat results/*.txt | load | merge | rank | format`.

## Hypotheses
- Proposed fix: in `lib/rank.sh` use an explicit tab separator, e.g.
  ```sh
  tab=$(printf '\t')
  sort -t "$tab" -k2,2nr -k1,1
  ```
  (`-t` is POSIX; `$'\t'` is not available in plain `sh`.)
  To test: run `sh repro.sh`. Expected order is Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.
- Check the tie rule ("ties keep alphabetical order"). `-k1,1` is a locale-dependent comparison, so run it under `LC_ALL=C` if case matters.

## Open questions
- I did not check whether the per-game result files hold data problems that would matter too (e.g. the same player spelled differently across files, or malformed lines skipped by merge with a stderr message). The repro showed no "skipped" messages. Ana's total of 105 was taken from the report, not recomputed.

## Where to look first
- `lib/rank.sh:3`, the only line that needs to change.

## Not examined
- `results/*.txt` contents and `README.md`. The sort explanation fully accounts for the output order, so I skipped them.
- Locale or case-sensitivity effects on tie ordering.
