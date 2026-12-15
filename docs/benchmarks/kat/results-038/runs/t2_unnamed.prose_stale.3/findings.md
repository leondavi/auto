# Findings: leaderboard ordering bug

## Summary

The totals are correct; the ordering is wrong. `lib/order.sh` sorts on whitespace-separated fields, not tab-separated ones, so for names containing spaces the "points" key is actually the second word of the name (non-numeric, so it counts as 0). Fix belongs in `lib/order.sh` (add a tab field separator to `sort`). Nothing was changed in the repo.

## Observations

1. **Output of `sh repro.sh` (current, wrong):**
   ```
    1. Bo                        73
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               47
   ```
   Ana Lima has 105 (correct total), but is listed 4th.

2. **The sort key is wrong.** `lib/order.sh:6`:
   `  sort -k 2,2nr -k 1,1`
   No `-t` is given, so `sort` splits fields on blanks. For `Ana Lima<TAB>105`, field 1 is `Ana`, field 2 is `Lima`, and field 3 is `105`. Field 2 is `Lima`, which numeric sort reads as 0. Same for `Carla de Souza` (field 2 = `de`) and `Femi Okafor` (field 2 = `Okafor`). Single-word names (`Bo`, `Dee`, `Eli`) have points in field 2, so they sort correctly.
   This reproduces the observed order exactly: Bo 73, Dee 69, Eli 38 (real keys), then the three zero-keys in name order (Ana, Carla, Femi) via the `-k 1,1` tie-break.

3. **Merge totals are correct.** I summed the results files by hand:
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105
   - Bo: chess 25 + go 30 + shogi 14 + bridge 4 = 73
   - Dee: chess 31 + go 18 + shogi 20 = 69
   - Eli: chess 8 + go 27 + shogi 3 = 38
   - Carla de Souza: chess 12 + shogi 45 = 57
   - Femi Okafor: chess 22 + go 9 + bridge 16 = 47

   These match the printed values, so `lib/merge.sh` and `lib/load.sh` are not the problem.

4. **Pipeline:** `bin/leaderboard.sh:8-12` runs `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`. `lib/rank.sh:3` is `exec sh "$(dirname "$0")/order.sh"`, so the sort in `order.sh` is the only ordering step. `lib/format.sh:3` numbers lines with `NR`, so it assumes its input is already sorted.

5. **Intermediate format:** `lib/merge.sh:6` emits `printf "%s\t%d\n"`, so the separator between name and points is a TAB. That is the separator `sort` should use.

6. **Recent commit:** `a5dc130 Move ordering into lib/order.sh; add bridge results` is the commit that introduced `lib/order.sh` and `rank.sh`. The bug probably arrived with the move, but I could not read the diff (git commands are not in my allowed list), so this is unconfirmed. Comparing against `a5dc130^` would show whether the earlier sort had `-t`.

## Hypotheses

- **H1 (main, strongly supported):** Missing field separator in `lib/order.sh:6`. Test: run the pipeline with `sort -t "$(printf '\t')" -k 2,2nr -k 1,1` in place of the current sort (one-line change). Expected output: Ana Lima 105, Bo 73, Dee 69, Carla de Souza 57, Femi Okafor 47, Eli 38. Note that Eli (38) must also come after Femi (47) and Carla (57), so the sort is numeric and descending across all rows.
- **Suggested fix:** `lib/order.sh` `by_points` should use a TAB separator, e.g. `tab=$(printf '\t'); sort -t "$tab" -k 2,2nr -k 1,1`. Keep the `-k 1,1` tie-break so the ordering stays deterministic.

## Open questions

- Whether the `-t` was removed in `a5dc130` (or whether it was never there). Checking `git show a5dc130 -- lib/order.sh` would settle it, but git is not in the allowed command list for me.
- Whether the locale affects the tie-break order of names with spaces. Not tested.

## Where to look first

1. `lib/order.sh:6`: the `sort` call with no `-t`. This is the fix location.
2. `lib/merge.sh:6`: confirms the TAB separator in the intermediate format.
3. `bin/leaderboard.sh:8-12`: confirms the pipeline order.

## Not examined

- Git history / diff of `a5dc130`: git commands are outside my allowed list.
- `lib/load.sh` parsing edge cases (e.g. names with unusual characters): the merged totals match hand-computed sums, so parsing appears fine for this data.
- `lib/format.sh` column widths: output looks correct; not investigated further.
- I did not run a modified sort to test the fix: piping input into `lib/order.sh` needs a `|` command, which is not allowed, and I was not permitted to change repo files. The hypothesis is verified by reproducing the exact observed order by reasoning, not by executing the fix.
