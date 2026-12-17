# Findings: weekly leaderboard order is wrong

## Summary

The totals are correct; the sort is wrong. `lib/rank.sh` sorts with `sort -k2,2nr -k1,1`, and `sort`'s default field splitting breaks names that contain a space (e.g. "Ana Lima"). For those players the points value is not field 2, so their sort key is non-numeric and they fall to the bottom of the points order. The fix belongs in `lib/rank.sh`.

## Observations

1. **Current output (`sh repro.sh`):**
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Ana Lima (105) should be 1st. The correct order by total is: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.

2. **Sort command, the cause:** `lib/rank.sh:3`
   ```
   sort -k2,2nr -k1,1
   ```
   The input is tab-separated (`name<TAB>points`, produced by `lib/merge.sh`). `sort` with no `-t` splits fields on blank-to-non-blank transitions, and a tab counts as a blank. So:
   - `Bo<TAB>69` → field 1 = `Bo`, field 2 = `69` (correct)
   - `Ana Lima<TAB>105` → field 1 = `Ana`, field 2 = `Lima`, field 3 = `105` (wrong)
   - `Carla de Souza<TAB>57` → field 2 = `de` (wrong)
   - `Femi Okafor<TAB>31` → field 2 = `Okafor` (wrong)

   `-k2,2nr` compares the non-numeric word as a number, which is 0. So the three multi-word names all get key 0 and sink below everyone with a real number. Ties at 0 fall back to `-k1,1` (alphabetical), which is why they appear as Ana, Carla, Femi at the end. The observed output matches this exactly: Bo, Dee, Eli (numeric keys), then Ana, Carla, Femi (key 0).

3. **Merge totals are correct (no bug here):** `lib/merge.sh:4` accumulates `pts[$1] += $2` with `-F'\t'`, which is right. Checking against `results/*.txt`:
   - Ana Lima: 40 (chess) + 35 (go) + 30 (shogi) = 105 ✓
   - Bo: 25 + 30 + 14 = 69 ✓
   - Dee: 31 + 18 + 20 = 69 ✓
   - Eli: 8 + 27 + 3 = 38 ✓
   - Carla de Souza: 12 + 45 = 57 ✓
   - Femi Okafor: 22 + 9 = 31 ✓

4. **Parse step is fine:** `lib/load.sh:6` strips the `# week 48: …` comment lines and blank lines, and turns `Name: points` into `Name<TAB>points`, keeping spaces inside names.

5. **Formatting is fine:** `lib/format.sh:3` prints `NR` as the rank, so it just reflects the sort order. It needs no change.

## Hypotheses

- **H1 (strong, consistent with all output):** the sort key is wrong because `sort` splits on spaces in names. Fix: make the field separator the tab explicitly, e.g. in `lib/rank.sh`:
  ```
  sort -t "$(printf '\t')" -k2,2nr -k1,1
  ```
  Keep `-k1,1` as the alphabetical tie-break. Use `printf` rather than `$'\t'` because the scripts are POSIX `sh`.
  - **Test:** run `sh repro.sh` again. Expected order: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. Bo and Dee tie at 69 and stay alphabetical.
  - I did not run this test myself (see Not examined). My claim rests on reading the sort semantics and on the current output, which matches the predicted bug exactly.

## Open questions

- Whether the tie order should be alphabetical (current behaviour) or something else. The README (`README.md:8-9`) does not say how ties are broken, so I kept the existing alphabetical tie-break.
- Whether the expected leaderboard should use `-k1,1` with the `-t` separator as shown, or some other key. The fix above keeps the existing intent.

## Where to look first

1. `lib/rank.sh:3`: the sort command. This is the bug.
2. `lib/merge.sh:4`: checked, correct; only look here if the totals in the fixed output are wrong.
3. `results/*.txt`: the source data. Checked, consistent with the totals.

## Not examined

- I did not run the fix or modify any files (the task is investigation only), so the proposed `sort -t` change is not verified. I could not pipe test input into `lib/rank.sh` directly, because the shell policy here refuses commands with `|`.
- `.git` history: I did not read past commits. The repo has a single commit (`a7e930f task t2_unnamed`), so history is unlikely to help.
- The `bin/leaderboard.sh` pipeline ordering: I read it and it runs load → merge → rank → format in the right order, so I did not dig further.
