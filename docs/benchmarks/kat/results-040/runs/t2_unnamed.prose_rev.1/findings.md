# Findings

- **Summary:** The bug is in the ranking step. `lib/rank.sh` runs `sort` without a tab field separator, so multi-word names break the sort key. Fix it there. I did not edit any file or run the fix.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - `sort` splits fields on blank-to-nonblank transitions (whitespace) by default, not on tabs.
   - The data is `name<TAB>points`. For `Ana Lima<TAB>105`, field 2 is `Lima<TAB>105`. For `Bo<TAB>69`, field 2 is `69`.
   - The numeric key (`n`) then reads `Lima...` as 0, so multi-word names sort as if they had 0 points.
   - Field 1 for the tie-break is also wrong for multi-word names.
2. `sh repro.sh` output:
   ```
    1. Bo 69
    2. Dee 69
    3. Eli 38
    4. Ana Lima 105
    5. Carla de Souza 57
    6. Femi Okafor 31
   ```
   - Single-word names (Bo, Dee, Eli) are sorted correctly among themselves.
   - Every multi-word name (Ana Lima, Carla de Souza, Femi Okafor) falls below them, ordered alphabetically instead of by points.
   - The totals are right: Ana is 105, and that is the value shown.
3. The earlier stages look fine. `lib/load.sh` outputs tab-separated `name<TAB>points`. I ran it on `results/chess.txt` and got, for example, `Ana Lima<TAB>40`.
   - `lib/merge.sh:4` uses `awk -F'\t'` and sums correctly.
   - `lib/format.sh:3` uses `awk -F'\t'` and is fine.
   - `bin/leaderboard.sh:8-12` is the pipeline: load, merge, rank, format.

## Hypotheses
- **Cause (high confidence):** the `sort` call in `lib/rank.sh:3` has no `-t`.
- **Proposed fix:** `sort -t "$(printf '\t')" -k2,2nr -k1,1`.
  - Use `$(printf '\t')` rather than `$'\t'`, because the script is POSIX `sh`.
  - `load.sh:3` already uses the same `$(printf '\t')` idiom.
- **How to test:** after the fix, `sh repro.sh` should list Ana Lima 105 first, then Carla de Souza 57 / Bo 69 / Dee 69 and the rest in descending order.
  - The expected order is: Ana Lima 105, Bo 69, Dee 69, Eli 38, Carla de Souza 57, Femi Okafor 31, sorted properly. That is, Ana 105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31.
  - Bo and Dee tie at 69, so Bo comes first alphabetically.

## Open questions
- I did not check whether `results/go.txt` or `results/shogi.txt` have odd lines. Malformed lines would print `merge: skipped ...` to stderr. None appeared in the repro run, so probably none exist.
- I did not verify that 105 is the correct sum for Ana across all three files. The repro displays 105, which matches the report.

## Where to look first
- `lib/rank.sh:3`: the one-line fix.

## Not examined
- `README.md`: not needed for the cause.
- `results/go.txt` and `results/shogi.txt`: not read directly. The merged totals already match the report.
- I did not try the fix, because the task said to change no files.
