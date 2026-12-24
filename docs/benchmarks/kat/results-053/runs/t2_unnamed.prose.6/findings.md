# Findings: weekly leaderboard misordered

## Summary
The point totals are correct (merge sums are right for every player); the wrong order comes from the ranking step. `lib/rank.sh` sorts with `sort -k2,2nr -k1,1`, which uses default whitespace field splitting. Names with spaces (Ana Lima, Carla de Souza, Femi Okafor) therefore make field 2 a surname word instead of the points number, so those players sort as if they had 0 points. The fix belongs in `lib/rank.sh`, not in `merge.sh` or `format.sh`.

## Observations
1. **Cause, `lib/rank.sh:3`:** `sort -k2,2nr -k1,1`
   - Input lines are `name<TAB>points` (produced by `lib/merge.sh:6`, `printf "%s\t%d\n"`). `sort` with no `-t` splits on blanks and tabs, so for `Ana Lima<TAB>105` field 2 is `Lima`, not `105`. Single-word names (Bo, Dee, Eli) are fine.
   - Consequence: Ana Lima (105), Carla de Souza (57), Femi Okafor (31) all get numeric key 0 and sort among themselves alphabetically, below Eli (38). Observed output from `sh repro.sh`:
     ```
      1. Bo                        69
      2. Dee                       69
      3. Eli                       38
      4. Ana Lima                 105
      5. Carla de Souza            57
      6. Femi Okafor               31
     ```
     This matches the bug exactly: Ana is placed as if she had 0 points, after Eli (38), and Carla and Femi follow alphabetically.
2. **Totals are correct.** Summing the result files by hand:
   - Ana Lima: chess `results/chess.txt:2` "Ana Lima: 40" + go `results/go.txt:2` "Ana Lima: 35" + shogi `results/shogi.txt:2` "Ana Lima: 30" = 105 (matches).
   - Bo: 25 + 30 + 14 = 69. Dee: 31 + 18 + 20 = 69. Eli: 8 + 27 + 3 = 38. Carla: 12 + 45 = 57. Femi: 22 + 9 = 31. All match output.
3. **Intended order, `lib/rank.sh:2`:** `# Order players by points, most first; ties keep alphabetical order.` The `sort` line does not implement this for multi-word names.
4. **Parsing is fine, `lib/load.sh:6`:** the regex `s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/` correctly keeps the full name including spaces and emits a tab before the number.
5. **Merge is fine, `lib/merge.sh:4` and `:6`:** `pts[$1] += $2` keyed on the full name, output `printf "%s\t%d\n"`.

## Hypotheses
- **H1 (strong, the bug):** `sort` splits on whitespace, so multi-word names break the `-k2,2nr` key. Fix: make the field separator a tab, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `-t "$tab"`, with `tab=$(printf '\t')` defined as in `lib/load.sh:3`). With `-t` set to a tab, `-k2,2nr` picks the points field and `-k1,1` keeps the full name for the alphabetical tie-break.
  - To test: run the pipeline on the results with the fixed `rank.sh` and check that Ana Lima is first with 105, then Bo and Dee (69, alphabetical), Carla (57), Eli (38), Femi (31).
  - Note: I did not run the fix (the repo must not be changed in this task), and I could not pipe test input here, so H1 is confirmed by reading and by the arithmetic that matches the output, not by a modified run.
- **H2 (less likely):** a different sort key would also work, e.g. `sort -t "$tab" -k2,2nr -k1,1` vs. `awk`-based sort. Any fix must keep a tab delimiter, because names contain spaces and `-k1,1` must keep the whole name.

## Open questions
- Whether the expected tie-break is exactly alphabetical on the full name (current README and comment say "ties keep alphabetical order"). Bo and Dee are tied at 69; with the fix Bo would be listed before Dee. This matches the comment, but I did not confirm with the owner.
- Whether `format.sh` column widths (`%-22s`) need changing for long names (e.g. "Carla de Souza" is 14 chars, fits). Not a concern for this bug.

## Where to look first
1. `lib/rank.sh:3`: the only line that needs changing. It is the root cause.
2. `repro.sh` and `bin/leaderboard.sh:8-12`: the pipeline order (load, merge, rank, format). Confirms rank runs after merge, so the input is `name<TAB>total`.
3. `lib/merge.sh:4-6`: confirms the tab-separated output format that rank must split on.

## Not examined
- `.git` history beyond the single commit `7cab2b7 task t2_unnamed`: no earlier versions to compare, and it's not needed for the cause.
- `bin/leaderboard.sh` error handling and `set -eu` behavior: not related to the ordering symptom.
- Running `sh bin/*` was refused (needs approval), so I used `sh repro.sh` output and file reads instead. I ran `sh lib/load.sh` with no input (no output, as expected) but did not run the stages with piped input, because pipes were not permitted in this session.
