# Findings: weekly leaderboard ordering bug

## Summary
The totals are correct; the ordering is wrong. `lib/rank.sh` sorts with `sort -k2,2nr -k1,1` without setting a tab delimiter. Sort's default field splitting breaks on spaces too, so for names containing a space (Ana Lima, Carla de Souza, Femi Okafor) the "points" key is actually the second word of the name, which is non-numeric and sorts as 0. Fix belongs in `lib/rank.sh`, not in `merge.sh`, `load.sh` or `format.sh`.

## Observations (most important first)

1. **Sort key uses whitespace splitting, but records are tab-separated.** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   Input from `lib/merge.sh` is `name<TAB>points` (e.g. `Ana Lima<TAB>105`). Default `sort` treats both spaces and tabs as field separators, so `Ana Lima<TAB>105` splits into fields `Ana`, `Lima`, `105`. Key 2 becomes `Lima` for Ana, `de` for Carla, `Okafor` for Femi (all sort as 0 numerically). Single-word names (Bo, Dee, Eli) still have points in field 2, which is why they order correctly.

2. **Observed output (`sh repro.sh`)**, confirming the symptom:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Expected order by points desc, ties alphabetical: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.
   Note Ana/Carla/Femi land after the single-word players with 38+, consistent with them sorting as key 0 and then by name (Ana < Carla < Femi) — that is exactly what the bug predicts.

3. **Merge totals are correct.** I added the per-game values by hand from `results/`:
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105 (`results/chess.txt:2`, `results/go.txt:2`, `results/shogi.txt:2`)
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31
   These match what `merge.sh` would output (`lib/merge.sh:4` keys on `$1` which is the full name including the space, because `load.sh` writes a tab). So the bug is not in aggregation.

4. **Parsing is correct.** `lib/load.sh:6` converts `Name: points` to `name<TAB>points`, preserving spaces inside names. Relevant line:
   `-e "s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/"`
   No malformed-line warnings appeared in the repro output.

5. **Formatting is not the cause.** `lib/format.sh:3` prints `NR`-based rank using `-F'\t'`, so it respects the tab. It just prints the order it receives.

## Hypotheses

- **H1 (strong, most likely):** `sort` in `lib/rank.sh` needs an explicit tab delimiter. Test: change to `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or a `tab=$(printf '\t')` variable as in `load.sh:3`) and re-run `sh repro.sh`; expect Ana Lima at #1 and the order listed above. Alternatively, test by running `printf 'Ana Lima\t105\nBo\t69\n' | sh lib/rank.sh` before and after.
- Caveat for the fixer: `-t` must be a literal single tab character. `-t '\t'` is wrong (sort will error or use the wrong delimiter in sh).

## Open questions

- None that block the fix. I did not confirm by running the fixed sort (see Not examined).
- Whether the locale affects the tie-break order (`-k1,1`) for names with accents/capitals; current data is ASCII so this doesn't matter for this report.

## Where to look first

1. `lib/rank.sh:3` — the sort command. This is the fix location.
2. `repro.sh` / `bin/leaderboard.sh:8-12` — pipeline order (load → merge → rank → format); confirms rank runs on tab-separated data.
3. `lib/merge.sh:3-6` — checked; aggregation is fine.

## Not examined

- I did not run the pipeline stage-by-stage (e.g. `sh lib/merge.sh` on piped input) because shell pipes and redirects are restricted in this run; the hypothesis is based on reading the code and the observed output, and the hand-computed totals.
- I did not modify any file in the repository (per instructions) and did not test a fix.
- `.git` history: the repo has one commit (`5b7cdc8 task t2_unnamed`), so I did not look at diffs; nothing suggested a recent regression.
- `README.md` describes intended behaviour ("prints them from most to fewest points") which matches the expected order above.
