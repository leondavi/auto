# Findings

## Summary

The leaderboard is mis-sorted because `lib/rank.sh` sorts with the default field separator (blanks), but its input is tab-separated. For any name containing a space, the sort key `-k2,2` lands on the second word of the name instead of the points. Single-word names (Bo, Dee, Eli) sort correctly by accident; multi-word names (Ana Lima, Carla de Souza, Femi Okafor) are ranked as if their points were 0. Ana Lima's 105 total is computed correctly; only the ordering is wrong. No file was changed.

## Observations

1. **Root cause: `lib/rank.sh:3`**
   `sort -k2,2nr -k1,1`
   No `-t` is given, so `sort` splits fields on blank-to-nonblank transitions. Input lines are `name<TAB>points` (produced by `lib/merge.sh:6`, `printf "%s\t%d\n"`). Both the tab and the spaces inside names act as separators:
   - `Bo<TAB>69` → fields `Bo`, `69` → key 2 = `69` (correct)
   - `Ana Lima<TAB>105` → fields `Ana`, `Lima`, `105` → key 2 = `Lima` (numeric value 0; the 105 is field 3)
   - `Carla de Souza<TAB>57` → key 2 = `de` (0)
   - `Femi Okafor<TAB>31` → key 2 = `Okafor` (0)

2. **Observed output: `sh repro.sh`** (run, output verbatim):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor              31
   ```
   Expected order (computed by hand from `results/*.txt`): Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.
   The totals are right: Ana Lima = 40+35+30 = 105; Bo = 25+30+14 = 69; Dee = 31+18+20 = 69; Carla = 12+45 = 57; Eli = 8+27+3 = 38; Femi = 22+9 = 31.

3. **Pipeline: `bin/leaderboard.sh:8-12`**
   `cat "$dir"/*.txt | load.sh | merge.sh | rank.sh | format.sh`. Each stage was checked; load and merge produce the right data (sums are correct), so the fault is in rank.

4. **Secondary, unordered intermediate: `lib/merge.sh:6`**
   `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   awk's `for (p in pts)` order is unspecified. This is harmless only because rank.sh fully sorts afterwards; any fix must keep the sort's order fully determined.

5. **Minor tie-break issue: `lib/rank.sh:3`, `-k1,1`**
   Even with a tab delimiter, `-k1,1` with default blank splitting would compare only the first word of the name for alphabetical ties. Using `-t` with a tab also fixes this (the whole name becomes key 1).

6. **Comment vs. behaviour: `lib/rank.sh:2`**
   `# Order players by points, most first; ties keep alphabetical order.`
   The comment describes the intended behaviour, which the code does not currently deliver for multi-word names. `README.md:8-9` says the board is printed "from most to fewest points"; that is also currently violated.

## Hypotheses

- **H1 (strong, consistent with all evidence):** Adding an explicit tab delimiter to the sort fixes it. Proposed change to `lib/rank.sh:3`:
  `sort -t "$(printf '\t')" -k2,2nr -k1,1`
  Test: `sh repro.sh` should print Ana Lima first, then Bo, Dee, Carla de Souza, Eli, Femi Okafor. (Not run; the next agent should run it after the fix.)
- Alternative fix with the same effect: in `lib/rank.sh`, `awk -F'\t' '{print}' | sort -t ...` is unnecessary; the `-t` flag alone is sufficient. Do not change `merge.sh` or `format.sh` for this bug; `format.sh` (`printf "%2d. %-22s %5d"`) prints the names correctly as the output shows.

## Open questions

- None on the cause. I did not verify the fix, because I was told not to change files.
- Whether the club wants ties sorted by full name rather than first word (the comment says "alphabetical"); the `-t` fix gives full-name ordering, which is the sensible reading.

## Where to look first

1. `lib/rank.sh:3` — the sort command; the bug is here. Fix: add `-t "$(printf '\t')"` (the same tab idiom `lib/load.sh:3` already uses).
2. `results/*.txt` — the input data, used to hand-check the expected totals and order. All lines are `Name: points`, one per player per game.
3. `repro.sh` / `bin/leaderboard.sh` — the entry point and pipeline; confirm the stage order if you change anything there (no change expected).

## Not examined

- `lib/load.sh` in detail: its output was confirmed to be `name<TAB>points` by the pipeline result (names with spaces are intact in the final output), so I did not dig further.
- Git history: the repo has one commit (`48ec508 task t2_unnamed`), so there is no history to compare against.
- Behaviour with other locales or `sort` implementations (GNU vs BSD): the observed output is from the local macOS/BSD `sort`. The `-t` fix is POSIX, so it should behave the same across implementations, but I did not test GNU sort.
- Did not run the proposed fix (repo must not be modified in this task).
