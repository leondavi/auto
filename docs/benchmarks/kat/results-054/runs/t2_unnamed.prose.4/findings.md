# Findings: weekly leaderboard order is wrong

## Summary
The point totals are computed correctly; the ordering step is wrong. `lib/rank.sh` sorts tab-separated `name<TAB>points` lines with plain `sort`, which splits fields on whitespace, so any name containing a space (Ana Lima, Carla de Souza, Femi Okafor) has its "points" key taken from the second word of the name. Those players sort as 0 and land after everyone with a numeric key. The fix belongs in `lib/rank.sh`.

## Observations (most important first)

1. **The ordering sort is the bug.** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   `sort` defaults to splitting fields on blanks, not tabs. The data from `lib/merge.sh` is tab-separated (`printf "%s\t%d\n"`, `lib/merge.sh:6`). For `Ana Lima<TAB>105`, field 2 is `Lima`; `-n` reads it as 0.

2. **Current output matches that explanation exactly.** `sh repro.sh` printed:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Bo and Dee (single-word names, key 69) and Eli (key 38) sort correctly by points. The three multi-word names all get key 0 (`Lima`, `de`, `Okafor`), so they sort after Eli and alphabetically among themselves (Ana, Carla, Femi), which is exactly the printed order.

3. **The totals are correct.** Summing the three result files by hand:
   - Ana Lima: 40 (chess) + 35 (go) + 30 (shogi) = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31

   The merged values shown in the output match these, so `load.sh`, `merge.sh` and `format.sh` are not the cause of the wrong order.

4. **Secondary issue, same line.** `-k1,1` also uses whitespace splitting, so the alphabetical tie-break uses only the first word of the name (`Ana` rather than `Ana Lima`). It doesn't affect the current data, but the fix should cover it too.

5. **Input files look well-formed.** `results/chess.txt`, `results/go.txt`, `results/shogi.txt` all use `Name: points` lines with a `# week 48: <game>` header, which `lib/load.sh` strips (`lib/load.sh:4`). No malformed lines are visible in them.

## Hypotheses

- **H1 (strong, consistent with all output):** Whitespace field splitting in `sort` at `lib/rank.sh:3`. Expected fix: give `sort` an explicit tab separator, e.g.
  `sort -t "$(printf '\t')" -k2,2nr -k1,1`
  (or `-t $'\t'` if the shell is bash; the scripts are `#!/bin/sh`, so use the `printf` form). Test: pipe a two-line sample such as `Ana Lima<TAB>105` and `Bo<TAB>69` through the new sort and confirm Ana comes first. Then run `sh repro.sh` and expect Ana Lima at 1st, Bo and Dee next (69 each, alphabetical), then Carla de Souza 57, Eli 38, Femi Okafor 31.
- Not yet tested. I did not run the sort in isolation (it needs a pipe, which this run does not allow). The reasoning above is based on the sort's default field handling and matches the observed output line for line.

## Open questions

- Whether the report's "other players look out of order too" refers only to these three multi-word names or to something else. With the sort fixed, Bo and Dee should tie at 69, and the expected order for them is alphabetical (Bo before Dee). Check that after the fix.
- Whether the intended tie-break is alphabetical by full name or by something else. The README (`README.md`) says nothing about ties. The existing code (`-k1,1`) implies alphabetical.

## Where to look first

1. `lib/rank.sh:3`. This is the bug. Change the sort to use a tab separator and keep the same key order (points descending, then name ascending).
2. `lib/merge.sh:6`. Output format is `%s\t%d`; the tab separator it produces is what the sort needs to honour. Don't change this; it's correct as is.
3. `lib/format.sh:3`. Uses `awk -F'\t'`, so it already handles tabs and names with spaces correctly. No change needed.

## Not examined

- `.git` history: the repository has a single commit (`29f199b task t2_unnamed`), so there is no history of earlier versions of `rank.sh` to compare against.
- The `results/` directory for other weeks or other files: only the three `.txt` files present in the folder were read.
- I did not modify any repository file, and I did not run any commands that would change the sort output beyond the given `sh repro.sh`.
