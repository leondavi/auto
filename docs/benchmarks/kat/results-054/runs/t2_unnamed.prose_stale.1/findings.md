# Findings: weekly leaderboard out of order

## Summary
The totals are computed correctly. The bug is in the sort step: `lib/rank.sh` sorts on whitespace-separated field 2, which for names with a space (e.g. "Ana Lima") is the surname, not the points. Ana Lima (105) lands 4th instead of 1st. Fix belongs in `lib/rank.sh` (sort key/field separator), not in merge or format. No repo files were changed.

## Observations (most important first)

1. **Sort key is the wrong field.** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   Input lines are `name<TAB>points`, but `sort` with default field separators splits on blanks *and* tabs. So "Ana Lima<TAB>105" has field 1 = `Ana`, field 2 = `Lima`, field 3 = `105`. The `-k2,2nr` key therefore compares surnames (`Lima`, `de`, `Okafor`) or the points for single-word names (`69`, `38`). Numeric reverse (`n`) on text yields no numeric order for those keys.

2. **Totals are correct.** Hand-summed from `results/*.txt`:
   - Ana Lima 40+35+30 = 105
   - Bo 25+30+14 = 69
   - Dee 31+18+20 = 69
   - Eli 8+27+3 = 38
   - Carla de Souza 12+45 = 57
   - Femi Okafor 22+9 = 31

   Expected order: Ana Lima 105, Bo 69, Dee 69 (tie, alphabetical), Carla de Souza 57, Eli 38, Femi Okafor 31.
   Actual (`sh repro.sh`): Bo 69, Dee 69, Eli 38, Ana Lima 105, Carla de Souza 57, Femi Okafor 31. The totals match; only ordering is wrong.

3. **Parser and merge look right.** `lib/load.sh` (sed) turns `Ana Lima: 40` into `Ana Lima<TAB>40` and `sh lib/load.sh` with no input prints nothing, as expected. `lib/merge.sh:4` (`NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`) uses `-F'\t'` correctly, so names with spaces survive here. Merge's output order is arbitrary (`for (p in pts)` at `lib/merge.sh:6`), which is why the sort step has to be correct.

4. **Formatter is fine.** `lib/format.sh:3` uses `-F'\t'` and `NR` for the rank number, so it only prints whatever order rank.sh produced.

5. **Docs state the intent.** `README.md:8-9`: "The leaderboard adds up every player's points across all games and prints them from most to fewest points."

## Hypotheses

- **H1 (primary, strong):** Cause is `lib/rank.sh:3` splitting on the space inside "Ana Lima" / "Carla de Souza" / "Femi Okafor". Test: change the sort to use the tab as separator and sort the last column numerically, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1` (quote the tab; `-t` takes one character). Then rerun `sh repro.sh`; expect the order in Observation 2. Also check that names containing spaces still sort alphabetically on the tie-break (`-k1,1` with `-t tab` compares the whole name).
- **H2 (locale):** `sort` collation may differ by locale (`LC_ALL`/`LANG`). The observed order could vary between machines even with the same bug; a fix with `-t` removes that dependence for the points key because `n` is numeric. Not verified across locales.

## Open questions

- I did not run the fixed sort command because I was not allowed to change files or pipe commands in the shell. The expected order above is derived by hand from the data, not from a run of the fix.
- Whether the tab separator is always a literal tab in `results/*.txt` (I only saw spaces in the `.txt` files; the `\t` comes from `lib/load.sh`). Confirmed the data files use `Name: points` form.

## Where to look first

1. `lib/rank.sh:3` — the sort line. This is the bug.
2. `lib/load.sh:6` — the conversion to tab-separated, which is why rank.sh sees a tab in the input.
3. `lib/merge.sh:3-7` — confirms how names are kept intact (`-F'\t'`); no change expected.

## Not examined

- `.git` history (`git log`) — I did not check whether the sort line changed recently; recent commit is `1367e07 task t2_unnamed`.
- Other locales / environments — only the default shell's sort behaviour was observed via `sh repro.sh`.
- Tests: none found in the repo (the glob showed no test directory).
