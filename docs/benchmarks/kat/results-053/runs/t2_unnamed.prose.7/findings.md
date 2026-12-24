# Findings

## Summary
The per-player totals are computed correctly; the bug is in the sort step. `lib/rank.sh` sorts with the default whitespace field separator, so for names containing a space (e.g. "Ana Lima") the sort key `-k2,2` lands on the surname, not the points. Those players get numeric key 0 and sink to the bottom. Fix belongs in `lib/rank.sh` (set the tab separator).

## Observations

1. **Sort key uses the wrong field (root cause).** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   No `-t` is given, so `sort` splits on blanks. The `merge.sh` output is `name<TAB>points`, so for "Ana Lima\t105" field 2 is `Lima` (numeric value 0), not `105`. Only single-word names (Bo, Dee, Eli) get their real points as the key. Ana Lima (`Lima`→0), Carla de Souza (`de`→0), and Femi Okafor (`Okafor`→0) all sort as zero, and the tie-break `-k1,1` then orders them alphabetically at the bottom.

2. **Actual output matches this exactly.** `sh repro.sh` printed:
   Bo 69, Dee 69, Eli 38, Ana Lima 105, Carla de Souza 57, Femi Okafor 31.
   Multi-word names are at the bottom in alphabetical order (Ana, Carla, Femi), single-word names are sorted by points (69, 69, 38).

3. **Totals are correct (recomputed by hand from `results/*.txt`).**
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31
   So `load.sh`, `merge.sh` and the data files are not the problem.

4. **Separator is tab everywhere else.** `lib/load.sh:3` defines `tab=$(printf '\t')` and `lib/load.sh:6` emits the tab between name and points. `lib/merge.sh:4` splits with `-F'\t'`, and `lib/merge.sh:6` prints `"%s\t%d"`. So the pipeline's own format is tab-separated, but `rank.sh` does not know that.

5. **Format step is not the cause.** `lib/format.sh:3`: `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. It uses tab correctly and prints in input order, so it faithfully shows the wrong order from rank.sh.

## Hypotheses

- **H1 (strong, consistent with all output):** Fixing the separator in `lib/rank.sh` makes the sort correct. Proposed change: `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `sort -t $'\t'` is not POSIX sh, so use the printf form, consistent with `lib/load.sh:3`). Expected result after fix: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31 (ties Bo/Dee alphabetical).
- **How to test:** run `sh repro.sh` after the change and confirm the order above. Also confirm no name is split, and that `-k1,1` with a tab separator compares the full name ("Carla de Souza" vs "Carla..." etc.).

## Open questions

- Whether any other script or doc relies on the current `rank.sh` output format (none found; only `format.sh` consumes it).
- Whether names containing a tab or a colon could occur in data; the sed in `load.sh` assumes not. Not checked against real data beyond the three files.

## Where to look first

1. `lib/rank.sh:3` — the sort command missing the tab separator. This is the fix location.
2. `lib/load.sh:3-6` — shows the tab-separated format the sort must agree with.
3. `lib/merge.sh:4-6` — confirms the tab format flowing into rank.

## Not examined

- `git log` / history: repo has a single commit (`cb0ea26 task t2_unnamed`), so there is no history of the bug to inspect.
- Automated tests: none found in the repo (no test directory or test script listed).
- `bin/leaderboard.sh` was read and is a plain pipeline; not examined further.
- No files in the repository were modified; `findings.md` is the only file created.
