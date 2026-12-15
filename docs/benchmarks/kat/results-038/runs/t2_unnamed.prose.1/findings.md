# Findings

## Summary

The totals are correct; the ordering is wrong. `lib/rank.sh` sorts on whitespace-separated fields, but player names contain spaces, so the sort key for "points" is the second word of the name instead of the number. Players with a multi-word name ("Ana Lima", "Carla de Souza", "Femi Okafor") get a key of non-numeric text, which sorts as 0 and drops them below everyone with a real score. The fix belongs in `lib/rank.sh`, not in the data or in `merge.sh`.

## Observations

1. **Root cause: `lib/rank.sh:3`** sorts with the default field separator (blanks):

   `sort -k2,2nr -k1,1`

   The input from `lib/merge.sh` is `name<TAB>points`, and the name may contain spaces. For "Ana Lima<TAB>105" the blank-separated fields are `Ana`, `Lima`, `105`. So `-k2,2nr` numerically sorts `Lima` (-> 0), not `105`.

2. **Current output (`sh repro.sh`) matches this exactly:**
   - Bo 69 and Dee 69 (single-word names, key = 69) are ranked 1 and 2, then Eli 38 (key = 38).
   - Ana Lima (105), Carla de Souza (57), Femi Okafor (31) all have key 0 and fall to positions 4–6, ordered alphabetically by `-k1,1` (Ana, Carla, Femi).
   - So Ana is 4th despite having the most points, and the others are out of order too.

3. **Data is correct.** Summing the per-game files gives the same totals `merge.sh` produces:
   - `results/chess.txt:2` `Ana Lima: 40`, `results/go.txt:2` `Ana Lima: 35`, `results/shogi.txt:2` `Ana Lima: 30` → 105
   - Bo: 25 + 30 + 14 = 69; Dee: 31 + 18 + 20 = 69; Eli: 8 + 27 + 3 = 38; Carla de Souza: 12 + 45 = 57; Femi Okafor: 22 + 9 = 31.
   - No malformed or duplicate lines in `results/*.txt` (only `# week 48: ...` comment headers, which `load.sh` drops).

4. **`lib/merge.sh:6`** `printf "%s\t%d\n", p, pts[p]` emits the tab-separated form that `rank.sh` needs, so merge is not the problem. Note that `merge.sh` uses `for (p in pts)`, so its output order is unspecified; this is harmless only because `rank.sh` is supposed to impose the order.

5. **`lib/format.sh:3`** `printf "%2d. %-22s %5d\n", NR, $1, $2` uses `-F'\t'`, so it handles spaces in names correctly. It is not the cause.

6. **`lib/load.sh:6`** splits `Name: points` on the colon, keeping the full name including spaces, and emits a tab. Correct.

## Hypotheses

- **H1 (strong, consistent with all observed output):** `rank.sh` needs a tab field separator, for example `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `sort -t $'\t'` in a bash-compatible shell; this script is `#!/bin/sh`, so use the `printf` form). With `-t` set to a tab, key 2 is the points value and the expected order is Ana 105, Bo 69, Dee 69, Eli 38, Carla 57, ... (correct order: Ana 105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31).
  - Test: run `sh repro.sh` after the change; expected order is Ana Lima 105, then Bo 69 and Dee 69 (tie broken alphabetically), Carla de Souza 57, Eli 38, Femi Okafor 31.
  - Quick check without editing: `sh lib/load.sh < results/go.txt | sh lib/merge.sh | sort -t "$(printf '\t')" -k2,2nr -k1,1` (should print in the expected order).

- **H2 (less likely):** the sort needs `-k2,2nr` to be `-k2,2nr` with an explicit field-separator of a blank-to-field form, e.g. `sort -k2,2nr -k1,1` with `-b` disabled. This does not fix anything, because blanks inside a name are still separators; only a tab separator works.

## Open questions

- Whether the tie-break for equal points (Bo and Dee, both 69) should be alphabetical (current behavior, from `-k1,1`) or something else. Current code gives Bo before Dee. The comment in `rank.sh:2` says "ties keep alphabetical order", so keep that.
- I did not confirm that the fix produces the exact intended order end-to-end. That is for the fixing agent to verify by running `sh repro.sh`.

## Where to look first

1. `lib/rank.sh:3` — the sort command. This is the bug. Fix the field separator here.
2. `repro.sh` and `bin/leaderboard.sh` — the pipeline order (load → merge → rank → format). Confirmed correct: `rank.sh` runs after `merge.sh`, so it sees the merged name/points lines.
3. `README.md:8-9` says the leaderboard "prints them from most to fewest points", which is the behavior that is currently broken.

## Not examined

- `.git` history: I did not check the git log for when `rank.sh` changed. The only commit is `1d0e6f7 task t2_unnamed`, so history is unlikely to help.
- I did not run any test beyond `sh repro.sh` and reading the files. I did not modify any repository file (per instructions), and I did not run the H1 quick-check command, because it writes nothing but would need a pipe that is not on the allowed list; the logic above was verified by reading the output and the data.
