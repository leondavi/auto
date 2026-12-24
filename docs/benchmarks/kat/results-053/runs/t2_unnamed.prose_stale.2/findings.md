# Findings: weekly leaderboard out of order

## Summary
The totals are correct; the ordering is wrong. The cause is `lib/rank.sh`, whose `sort` splits fields on whitespace instead of on the tab that separates name and points. Names with a space (Ana Lima, Carla de Souza, Femi Okafor) are therefore sorted by their last word, which is non-numeric, so they get a points key of 0. The fix belongs in `lib/rank.sh`.

## Observations (most important first)

1. `lib/rank.sh:3` is the cause:
   `sort -k2,2nr -k1,1`
   There is no `-t` option, so the default separator (blanks, with runs of blanks merged) is used. Input lines are `name<TAB>points`, e.g. `Ana Lima<TAB>105`. Splitting on blanks gives fields `Ana`, `Lima`, `105`. So `-k2,2nr` sorts on `Lima` (numeric value 0), not `105`.
   Observed output from `sh repro.sh`:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Players with one-word names (Bo, Dee, Eli) sort correctly by points. The three two-word names all get key 0 and fall to the bottom, ordered alphabetically by their first word (`-k1,1`, also blank-split). This matches the output exactly.

2. `lib/merge.sh:6` produces correct totals. The `for (p in pts)` loop has no order, which is fine because `rank.sh` is supposed to order. Totals checked by hand against `results/*.txt`:
   - Ana Lima: 40 (chess) + 35 (go) + 30 (shogi) = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Carla de Souza: 12 + 45 = 57
   - Eli: 8 + 27 + 3 = 38
   - Femi Okafor: 22 + 9 = 31

   The expected order is therefore Ana Lima 105, Bo 69, Dee 69 (tie, alphabetical), Carla de Souza 57, Eli 38, Femi Okafor 31.

3. `lib/load.sh:6` parses `Name: points` lines into `name<TAB>points` correctly for these inputs, including names with spaces (the regex captures everything before the colon). Comments (`# week 48: chess`) are removed at line 4. The totals above confirm this.

4. `lib/format.sh:3` prints `NR`, `$1`, `$2` with `awk -F'\t'`. It uses the tab separator correctly, so the format step is not the problem. It only numbers the lines in the order it receives them.

5. `bin/leaderboard.sh:8-12` chains the stages in the order load → merge → rank → format. No stage is out of order.

## Hypotheses
- **Primary (strong evidence, not yet tested by a changed run):** the `sort` in `lib/rank.sh` needs an explicit tab field separator. A fix along the lines of `sort -t "$(printf '\t')" -k2,2nr -k1,1` should give the expected order. To test it, run the pipeline with that change and compare with the expected order above. Do not run it with `sort -t ' '` or with an unquoted tab, since the shell may not pass a literal tab through.
- The `-k1,1` tie-breaker also splits on blanks. With the tab separator it will compare the full name, which is what the README means by "ties keep alphabetical order". This only matters for tied scores, and here only Bo and Dee tie (both 69, no spaces in their names), so the test result is unaffected.

## Open questions
- Sort locale: `sort` comparisons depend on `LC_ALL`. The tie-break between Bo and Dee is plain ASCII, so it does not matter here, but the next agent may want to confirm with `LC_ALL=C` if they add more tests.
- Whether `sort -t` with a `$(printf '\t')` argument works in this `sh` (macOS `/bin/sh`, zsh-invoked through `sh`). `load.sh` already uses the same `printf '\t'` idiom, so this should be fine, but it was not run.

## Where to look first
1. `lib/rank.sh:3`: the `sort` line. This is almost certainly the whole bug.
2. `lib/load.sh:3` and `lib/merge.sh:3-7` only if the fix in `rank.sh` does not give the expected order. Both were checked and look correct.
3. `results/*.txt`: the input data. Checked; totals are consistent with the expected output.

## Not examined
- `.git` history: I only looked at the current tree (commit `7dbc3d8 task t2_unnamed`). I did not check whether `rank.sh` changed recently.
- Other tests or a test harness: none exist in the repo (the file list has no test files).
- `results/` for hidden characters such as non-breaking spaces or CRLF line endings. The totals match hand-computed values, so no line was dropped, but I did not inspect bytes.
- I did not modify any repository file. I ran `sh repro.sh` once (read-only) and read the sources.
