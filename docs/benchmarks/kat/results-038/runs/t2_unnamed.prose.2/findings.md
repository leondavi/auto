# Findings: weekly leaderboard order is wrong

## Summary

The points totals are correct. The bug is in the ordering step: `lib/rank.sh` sorts with the default whitespace field splitting, but the records are tab-separated and names contain spaces. The sort key therefore lands on a word of the name (or on nothing), not on the points. The fix belongs in `lib/rank.sh`.

## Observations

1. **Root cause: sort key is not the points column.** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   `sort` splits fields on blanks by default. Tab counts as a blank, so for `Ana Lima<TAB>105` field 1 is `Ana`, field 2 is `Lima`, field 3 is `105`. The numeric key `-k2,2nr` reads `Lima` (non-numeric, so 0), not `105`.
   - Players with a single-word name (`Bo`, `Dee`, `Eli`) have points in field 2, so they sort correctly by points.
   - Players with multi-word names (`Ana Lima`, `Carla de Souza`, `Femi Okafor`) have a word in field 2, which sorts as 0. They fall below every single-word player with points above 0 and are ordered alphabetically among themselves.

2. **The output matches this explanation exactly.** `sh repro.sh` (run at start) printed:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Bo (69), Dee (69), Eli (38) sort by their real points. Ana Lima, Carla de Souza, Femi Okafor have key 0 and come after, alphabetically (Ana < Carla < Femi).

3. **Totals are correct.** I checked the sums by hand against `results/*.txt`:
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105 (`results/chess.txt:2`, `results/go.txt:2`, `results/shogi.txt:2`)
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31

   The `lib/merge.sh` sum (`pts[$1] += $2`) is therefore fine. No merge warnings were printed on stderr.

4. **Tab separator is intact.** `lib/load.sh:6` writes `\1$tab\2` (a literal tab), so the records really are tab-separated. `lib/merge.sh:3` uses `awk -F'\t'`, which handles this correctly. The problem is only in the `sort` call.

5. **Pipeline order.** `bin/leaderboard.sh:8-12` is `cat results/*.txt | load | merge | rank | format`. `lib/format.sh` prints `NR` as the rank, so a wrong order in `rank.sh` directly produces the wrong numbers.

## Hypotheses

- **Primary (high confidence):** Fix `lib/rank.sh` so the sort uses tab as the field separator. Example:
  ```sh
  sort -t "$(printf '\t')" -k2,2nr -k1,1
  ```
  With `-t` set to a tab, field 1 is the full name (spaces included) and field 2 is the points. The `-k1,1` tiebreak then sorts by full name. Expected output after the fix: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. This is a guess until run.
- **Test:** run `sh repro.sh` after the fix. Ana Lima should be 1st. Bo and Dee should tie at 69 with Bo first alphabetically. Check that the rank column is 1-6 in order.

## Open questions

- Does the intended tiebreak on equal points stay alphabetical (as the comment in `rank.sh:2` says, "ties keep alphabetical order")? I assumed yes.
- Locale: `sort` with the default locale may order names with accents or case differently. I did not test this. The current data has only ASCII names.

## Where to look first

- `lib/rank.sh:3`: the only line I believe needs to change.
- `lib/rank.sh:2`: the comment states the intended behaviour (most points first, ties alphabetical).

## Not examined

- `.git` history: I did not check `git log` or diffs to see whether `rank.sh` changed recently. The status at start was clean with one commit.
- `results/` and `lib/` were read in full. `lib/format.sh` and `lib/merge.sh` were read in full and look correct.
- I did not run modified sort commands, since shell pipes and redirection are restricted in this run, so the proposed fix is untested.
