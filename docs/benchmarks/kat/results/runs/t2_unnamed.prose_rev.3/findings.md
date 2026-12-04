# Findings

- **Summary:** The bug is in `lib/rank.sh`. `sort` splits fields on blanks, not tabs, so names containing a space break the numeric sort key. The fix is `-t` with a tab. I have not edited anything and have not run the fix.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - There is no `-t`, so `sort` uses its default field separator, which is a blank-to-non-blank transition (spaces and tabs).
   - For `Ana Lima<TAB>105`, field 1 is `Ana` and field 2 is `Lima<TAB>105`. Its numeric value is 0, because it starts with letters.
   - Single-word names such as `Bo<TAB>69` give field 2 = `<TAB>69`, which parses as 69. They sort correctly.
   - So the multi-word names (Ana Lima 105, Carla de Souza 57, Femi Okafor 31) all sort as 0 points.
2. `sh repro.sh` output matches this:
   ```
   1. Bo 69
   2. Dee 69
   3. Eli 38
   4. Ana Lima 105
   5. Carla de Souza 57
   6. Femi Okafor 31
   ```
   - The three single-word names are sorted correctly among themselves.
   - The three multi-word names come after them, ordered by the `-k1,1` tiebreak: `Ana`, `Carla`, `Femi`.
   - Bo and Dee are tied at 69, so the tiebreak is also correct there.
3. The earlier stages look correct:
   - `lib/load.sh:6` converts `Name: points` to `name<TAB>points`.
   - `lib/merge.sh:4` is `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`. It uses `-F'\t'`, so multi-word names are handled properly. The sums are right: Ana 40+35+30=105, Bo 69, Carla 57, Dee 69, Eli 38, Femi 31.
   - `lib/format.sh:3` is `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. It also uses a tab separator and is fine.
   - `merge.sh:6` iterates `for (p in pts)`, so its output order is arbitrary. This is harmless because rank sorts afterwards.
4. `lib/rank.sh:2` says "ties keep alphabetical order". Once the separator is fixed, `-k1,1` gives this, with the tie-break key also using the tab separator.

## Hypotheses
- Proven by reasoning and by the matching output. To confirm, run `printf 'Ana Lima\t105\nBo\t69\n' | sh lib/rank.sh` before and after the change.
- Fix: `sort -t "$(printf '\t')" -k2,2nr -k1,1`. POSIX `sh` has no `$'\t'`, and `load.sh:3` already uses the `tab=$(printf '\t')` idiom.
- Expected result after the fix: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.

## Open questions
- None about the cause.
- Whether tie order should be case-sensitive or locale-aware. No requirement was stated, and the current data has no such case.

## Where to look first
- `lib/rank.sh:3`: the only change needed.

## Not examined
- `.git` history.
- Edge cases such as names containing a colon or a trailing number. `load.sh` is not implicated in this report.
- Other locales' effect on `sort`.
