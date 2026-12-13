# Findings: weekly leaderboard out of order

## Summary
The point totals are correct; the ordering is wrong. The cause is almost certainly the sort step in `lib/rank.sh`, which uses the default whitespace field separator, so multi-word names ("Ana Lima", "Carla de Souza", "Femi Okafor") are split and the sort key lands on the wrong field. The fix belongs in `lib/rank.sh` (not in `merge.sh`, `load.sh`, or `format.sh`). Nothing has been changed in the repo.

## Observations

1. `lib/rank.sh:3` — `sort -k2,2nr -k1,1`
   The pipeline separates fields with TAB (`lib/load.sh:3,6` and `lib/merge.sh:6` emit `name\tpoints` via `printf "%s\t%d\n"`), but `sort` is not given `-t`, so it splits on runs of blanks. For "Ana Lima<TAB>105" the fields are `Ana`, `Lima`, `105`. `-k2,2` then sorts on `Lima` (not a number, treated as 0 by `-n`), not on the points. Single-word names (Bo, Dee, Eli) have points in field 2 and sort correctly, which is why they appear above the multi-word names.

2. Matching output: `sh repro.sh` prints
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor              31
   ```
   Bo, Dee, Eli are ordered by points. Ana Lima (105), Carla de Souza (57) and Femi Okafor (31) all have a sort key of 0 (field 2 is `Lima`, `de`, `Okafor`), so they fall to the tie-break `-k1,1` and appear alphabetically (Ana, Carla, Femi). That matches the reported symptom exactly, including Ana being 4th.

3. Totals are correct. Summing `results/*.txt` by hand (the `# week 48: ...` comment lines are skipped by `lib/load.sh:4`):
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31
   So `merge.sh` is not at fault for the numbers.

4. `lib/load.sh:6` strips trailing whitespace and splits on the last `:`, keeping internal spaces in the name, so "Ana Lima" reaches `merge.sh` intact as one name with a TAB before the points. That is the input the sort chokes on.

5. `lib/format.sh:3` — `printf "%2d. %-22s %5d\n", NR, $1, $2` relies on `merge` output being ordered; it does not sort. It is not the cause.

## Hypotheses

- **H1 (main):** `lib/rank.sh` needs `-t` set to TAB so the key is the points column: `sort -t "$(printf '\t')" -k2,2nr -k1,1`. Expected order after the fix: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31 (ties Bo/Dee alphabetical).
  - Test: `printf 'Ana Lima\t105\nBo\t69\nDee\t69\n' | sh lib/rank.sh` currently gives wrong output for Ana Lima; after the change it should put Ana first.
  - Test: run `sh repro.sh` after the fix and check the order above.
- **H2 (less likely):** `sort` locale affects `-k1,1` tie-breaking. Not needed to explain the bug; ignore unless H1 fails.

Note on the expected order: with `-k2,2nr` on the correct column, ranks are by points descending, ties alphabetical. The `-k1,1` key is a plain string compare, so "Bo" < "Dee" as expected.

## Open questions
- I did not run the pipeline stage by stage (only `sh repro.sh` as a whole). The H1 explanation is derived from reading `sort`'s default field splitting; it is strongly supported by the output pattern but not directly observed with a piped test.
- Whether the README's stated behavior ("prints them from most to fewest points") is the only contract; no tests exist in the repo to confirm.

## Where to look first
1. `lib/rank.sh` — the sort command. Fix here: set the field separator to TAB.
2. `lib/merge.sh` and `lib/load.sh` — confirm the TAB-separated contract they produce, so the fix matches it. No change expected.
3. `README.md` — states the intended behavior (most to fewest points).

## Not examined
- `.git` history beyond the single commit `93c0047 task t2_unnamed`; no bug-introducing diff was available to inspect.
- No tests or other scripts in the repo (`repro.sh` and `bin/leaderboard.sh` were read; the tree has no test directory).
- I did not execute the individual `lib/*.sh` stages with piped input, because pipes are refused in this headless run; the sort-field diagnosis is from code reading plus the output pattern.
