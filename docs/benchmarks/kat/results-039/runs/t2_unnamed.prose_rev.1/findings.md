# Findings

- **Summary:** The bug is in `lib/rank.sh`. `sort` splits fields on whitespace, but the data is tab-separated and names can contain spaces. For multi-word names, field 2 is not the points column. Not yet verified by running a fixed version.

## Observations
- `lib/rank.sh:3`: `sort -k2,2nr -k1,1`. There is no `-t`, so `sort` uses blank-to-nonblank transitions as field boundaries.
  - For `Ana Lima<TAB>105`, field 1 is `Ana` and field 2 is `Lima<TAB>105`. The numeric key reads "Lima..." as 0 (leading blanks are skipped, then a non-digit).
  - For single-word names (Bo, Dee, Eli), field 2 is the real points value.
- `sh repro.sh` output (the 3 two-word-or-more names sort as 0):
  ```
   1. Bo 69
   2. Dee 69
   3. Eli 38
   4. Ana Lima 105
   5. Carla de Souza 57
   6. Femi Okafor 31
  ```
  Single-word names come first, in correct descending order. The multi-word names follow, with 0 as their key. They are ordered by key 1 as a tiebreak, which is alphabetical on the first word: Ana, Carla, Femi. This matches the output exactly.
- `lib/merge.sh:4`: `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`. It uses `-F'\t'`, so it handles spaces in names correctly. Its output is `name<TAB>points`.
- `lib/format.sh:3` also uses `-F'\t'`, so it is fine.
- `lib/load.sh:6` produces the tab-separated `name<TAB>points`. I did not test it on its own.
- `bin/leaderboard.sh:8-12` is the pipeline: cat results, then load, merge, rank, format.

## Hypotheses
- Fix: in `lib/rank.sh:3` use `sort -t "$(printf '\t')" -k2,2nr -k1,1`. POSIX `sh` has no `$'\t'`, so use `printf` as `load.sh:3` does with `tab=$(printf '\t')`.
- Test: run `sh repro.sh`. Expect Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. Ties are alphabetical, so Bo comes before Dee.
- The report says "other players look out of order too". This is explained by the same cause, since all multi-word names sort as 0.

## Open questions
- Whether the totals are right (Ana 105, etc.). I did not check the `results/*.txt` inputs. `merge.sh` prints a "skipped malformed line" warning to stderr for bad lines, and none appeared in the repro.
- Locale: `sort` ordering of the name tiebreak may depend on the locale (`LC_ALL`). I did not check this.

## Where to look first
- `lib/rank.sh:3`. This is the only change needed.

## Not examined
- `results/*.txt`, `README.md`, `repro.sh` and the git history. The cause is already fully explained by the sort behaviour.
- Whether the fixed `sort` command behaves the same on BSD (macOS) and GNU `sort`. `-t` with a tab is standard POSIX.
