# Findings: weekly leaderboard order is wrong

## Summary

The per-player totals are correct; the bug is in the sort. `lib/order.sh` sorts
the `name<TAB>points` lines with `sort -k 2,2nr -k 1,1`, which splits fields on
whitespace, not on the tab. Any name containing a space (Ana Lima, Carla de Souza,
Femi Okafor) gets the wrong sort key, so the points are read from the wrong word
and those players fall into a group that sorts as 0. `sh repro.sh` reproduces it.
The fix belongs in `lib/order.sh` (tab-delimited sort), not in the totals code.

## Observations

1. **Root cause: sort key uses default whitespace field splitting.**
   `lib/order.sh:6`:
   ```
     sort -k 2,2nr -k 1,1
   ```
   The input is tab-separated (`lib/load.sh:6` and `lib/merge.sh:6` emit `\t`),
   but `sort` is not given `-t '\t'`. For `Ana Lima\t105`, whitespace fields are
   `Ana`, `Lima`, `105`, so key 2 is `Lima`, which numerically is 0. The same
   happens for `Carla de Souza\t57` (key 2 = `de`) and `Femi Okafor\t47`
   (key 2 = `Okafor`). Single-word names (Bo, Dee, Eli) have the points in field 2
   and sort correctly.

2. **Output of `sh repro.sh` (run during investigation, read-only):**
   ```
    1. Bo                        73
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               47
   ```
   Expected order: Ana Lima 105, Bo 73, Dee 69, Carla de Souza 57, Femi Okafor 47, Eli 38.
   The observed order matches the bug exactly: Eli (38, key is a real number)
   is placed above the three multi-word names (key 0), and those three are then
   ordered by name among themselves (Ana, Carla, Femi).

3. **Totals are correct (checked by hand against `results/*.txt`).**
   - Ana Lima: 30 (shogi) + 35 (go) + 40 (chess) = 105
   - Bo: 14 + 30 + 25 + 4 (bridge) = 73
   - Dee: 20 + 18 + 31 = 69
   - Carla de Souza: 45 + 12 = 57
   - Femi Okafor: 9 + 22 + 16 (bridge) = 47
   - Eli: 3 + 27 + 8 = 38

   So `lib/merge.sh` (awk `pts[$1] += $2`) is not the problem.

4. **Pipeline wiring** (`bin/leaderboard.sh:8-12`): `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`.
   `lib/rank.sh:3` is `exec sh "$(dirname "$0")/order.sh"`, so the sort is done in
   `order.sh`. `lib/format.sh:3` only numbers lines in input order, so it does not
   reorder anything. The ordering is entirely determined by `order.sh`.

5. **Comment in `lib/order.sh:4` says the intent:** "`name<TAB>points` lines, most
   points first, ties by name." The code does not match this for names with spaces.

6. **Recent commit:** `9d479d6 Move ordering into lib/order.sh; add bridge results`.
   The sort was likely moved into `order.sh` in this commit (per the commit message), so
   the bug may have been introduced there. Not verified (see Not examined).

## Hypotheses

- **H1 (strong, consistent with the output above):** the tab is not used as the sort
  field separator. Fix: use an explicit tab separator, e.g.
  `sort -t "$(printf '\t')" -k 2,2nr -k 1,1` in `lib/order.sh:6`. Note that
  `-k 1,1` then compares the whole name with the tab-delimited field, which is the
  intended tie-break.
  - Test: after the fix, `sh repro.sh` should print Ana Lima 105 first and Eli 38
    before Femi Okafor 47 (order: Ana Lima, Bo, Dee, Carla de Souza, Femi Okafor, Eli).
    Also test with a name containing a space and a tie in points, to confirm the
    name tie-break.
- **H2 (less likely):** locale-dependent comparison in `sort` could change the
  name tie-break. Not indicated by this data, since no two players share the same
  points.

## Open questions

- I could not run the sort in isolation (for example `printf ... | sh lib/order.sh`)
  because pipes are refused in this run. The explanation for the order is inferred
  from the field-splitting rules and matches the `repro.sh` output exactly, but I did
  not execute `sort` on a standalone test input.
- Whether the old (pre-`9d479d6`) ordering code handled tabs; I could not run
  `git show` or `git diff` here, so I did not see the previous version.

## Where to look first

1. `lib/order.sh:6` — the `sort -k 2,2nr -k 1,1` line. This is the defect.
2. `lib/order.sh:4` — the comment stating the intended ordering.
3. `lib/rank.sh:3` — the `exec` that hands off to `order.sh`; confirms the sort is
   the only ordering step.
4. `results/*.txt` — test data; the three multi-word names are the affected players.

## Not examined

- `git show 9d479d6` / git history: `git` commands were not in the allowed list for
  this run, and the `.git` objects are compressed. I did not check what the
  pre-refactor sort looked like.
- `lib/load.sh` regex in detail: it correctly produces tab-separated output for the
  names used here (confirmed by the totals being right), so I did not analyse edge
  cases such as trailing spaces in names.
- Whether `format.sh`'s `%-22s` width matters: it only affects column layout, not order.
