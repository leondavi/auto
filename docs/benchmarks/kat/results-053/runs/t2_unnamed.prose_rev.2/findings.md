# Findings

- **Summary:** The ranking step uses `sort` with default whitespace field splitting on tab-separated data, so names containing spaces split into several fields and the points column is misread. The fix belongs in `lib/rank.sh`.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`. There is no `-t`, so fields split on blank-to-nonblank transitions (spaces and tabs). The data is `name<TAB>points` (made by `lib/load.sh` and `lib/merge.sh`). For "Ana Lima<TAB>105", field 1 is "Ana" and field 2 is "Lima<TAB>105". Numeric sort of "Lima..." reads as 0. For one-word names ("Bo<TAB>69") field 2 is correct.
2. `sh repro.sh` output:
   ```
    1. Bo 69
    2. Dee 69
    3. Eli 38
    4. Ana Lima 105
    5. Carla de Souza 57
    6. Femi Okafor 31
   ```
   Single-word names come first, sorted by points. All multi-word names (Ana Lima, Carla de Souza, Femi Okafor) come after them, so their points count as 0. That matches the bug. Ana Lima sits at 4th only because she is first alphabetically among the 0-valued rows. Carla (57) and Femi (31) are also misplaced.
3. `lib/merge.sh:4`: `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`. It uses `-F'\t'` correctly, and the totals look right (Ana = 105 is displayed). Its `for (p in pts)` output order is arbitrary, which is harmless once rank sorts correctly.
4. `lib/format.sh:3`: `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. It is tab-aware and fine.
5. `lib/load.sh:6` is tab-aware, and the names with spaces survive intact. Its output was not run in isolation (see Not examined).

## Hypotheses
The cause is the missing `-t` in `lib/rank.sh`. Suggested fix: `sort -t "$(printf '\t')" -k2,2nr -k1,1`. This is POSIX-portable, unlike `$'\t'`. After the fix, expected order: Ana Lima 105, Bo 69, Dee 69, Eli 38, Carla de Souza 57... that is, sorted by points, so Ana 105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31. To test, run `sh repro.sh` and check Ana is 1st, and that Bo/Dee tie stays alphabetical. I could not run the fix, because I was told not to edit files.

## Open questions
- I did not confirm that the per-player totals in `results/*.txt` are right. Ana = 105 is shown in output, which matches the report.
- I did not check whether any result lines are skipped as malformed. `merge.sh` writes those to stderr, and `repro.sh` printed no such messages.

## Where to look first
- `lib/rank.sh:3`: the only change needed.

## Not examined
- `results/*.txt` contents and `README.md`: the output already matches the report, and the cause is in the code.
- `load.sh` and `merge.sh` run in isolation: they read only stdin, so running them with a file argument gives no output. I did not set up a pipe because of the command restrictions.
- The `sort` hypothesis was not run directly on sample data. It follows from standard `sort` behavior and fits the observed output.
