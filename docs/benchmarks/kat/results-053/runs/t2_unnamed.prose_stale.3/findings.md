# Findings: leaderboard order is wrong

## Summary
The point totals are correct; the ordering is wrong. `lib/rank.sh` sorts with the default blank-separated field splitting, but its input is tab-separated and names can contain spaces, so the sort key for any multi-word name is the wrong field. Players with two-word names (Ana Lima, Carla de Souza, Femi Okafor) get a numeric key of 0 and sink to a position set by alphabetical order of their first word.

## Observations
1. `lib/rank.sh:3` — `sort -k2,2nr -k1,1`
   Default `sort` splits fields on blanks, not tabs. Input lines are `name<TAB>points` (produced by `lib/merge.sh:6`, `printf "%s\t%d\n"`). For "Ana Lima\t105", field 1 is `Ana`, field 2 is `Lima\t105`, whose leading numeric value is 0. Single-word names (Bo, Dee, Eli) sort correctly.
2. `lib/merge.sh:6` — `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   Totals are computed correctly (awk `-F'\t'` keeps spaces inside names). Output order is awk's arbitrary `for (p in pts)` order, so it is not a reliable input order; the sort must be the thing that orders.
3. Current `sh repro.sh` output (ran it):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Ana (key 0) falls between Eli (38) and Carla (key 0), ordered alphabetically among the zero-key players: Ana < Carla < Femi.
4. Totals check out by hand from `results/*.txt`:
   - Ana Lima: 40 + 35 + 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31
5. `bin/leaderboard.sh:8-12` pipes `cat results/*.txt | load | merge | rank | format`. `lib/format.sh:3` uses `NR` for rank numbers, so it relies on rank.sh having ordered the lines.
6. `lib/load.sh:6` strips the `Name: points` colon and emits a tab. It is correct for multi-word names (the regex captures the full name).

## Hypotheses
- **Primary (strongly supported by the output above):** the sort key is wrong because `sort` needs `-t` set to a tab. Fix: `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `sort -t '	' ...` with a literal tab). Expected order after the fix (derived by hand): Ana Lima 105, Bo 69, Dee 69 (tie, alphabetical), Carla de Souza 57, Eli 38, Femi Okafor 31.
  - Test: after the fix, `sh repro.sh` should list the six players in that order. Also check that names with spaces stay intact in the output.
- Tie-break `-k1,1` also operates on the whole field 1 only after the tab fix; with a tab separator, field 1 is the full name, so alphabetical tie-breaking works as intended.
- Possible locale issue (not yet tested): sort collation could differ on other machines, but this does not explain the observed bug.

## Open questions
- None about the cause. I did not run the fixed pipeline, because I was told not to change repository files, and I could not run the pipeline with a modified sort without writing a file. The expected order above is derived by hand.
- Whether the intended tie-break is alphabetical by full name (README does not specify). The current code intends alphabetical (`-k1,1`).

## Where to look first
- `lib/rank.sh:3` — the only line causing the wrong order. Fix belongs here (the sort field separator), not in merge or load.
- `lib/merge.sh:6` — confirmed correct totals; no change needed. Optionally, output could be sorted here, but keeping ordering in rank.sh is the intended design.
- `README.md:8-9` — spec: "prints them from most to fewest points."

## Not examined
- `.git` history: not inspected; the single commit `6f89eea task t2_unnamed` is the only one listed in git status context.
- Test suite: none found in the file listing (only `bin/`, `lib/`, `results/`, `repro.sh`, `README.md`).
- Behavior under non-C locales in depth; no need given the observed bug.
- I did not modify any repository file.
