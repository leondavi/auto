# Findings

## Summary
The totals are correct; the ordering is wrong. `lib/rank.sh` sorts on whitespace-delimited fields, but the pipeline's records are tab-separated and names can contain spaces. For multi-word names, the sort key becomes the second word of the name (e.g. "Lima"), which numeric-sorts as 0. That pushes Ana Lima (105), Carla de Souza (57) and Femi Okafor (31) to the bottom of the sort ordering and misorders them. No file has been changed.

## Observations
1. **Root cause (most important):** `lib/rank.sh:3`
   `sort -k2,2nr -k1,1`
   Default `sort` splits fields on blanks, not on the tab that `load.sh`/`merge.sh` emit. For `Ana Lima<TAB>105`, field 2 is `Lima`, not `105`. Non-numeric `Lima` under `-n` is 0. Same for `de` (Carla de Souza) and `Okafor` (Femi Okafor). Single-word names (Bo, Dee, Eli) have field 2 = points, so they sort correctly.
2. **Actual output (`sh repro.sh`):** Bo 69, Dee 69, Eli 38, then the 0-key group in alphabetical order: Ana Lima 105 (4th), Carla de Souza 57 (5th), Femi Okafor 31 (6th). This matches the reported symptom exactly.
3. **Totals are correct** (hand-checked against `results/*.txt`):
   - Ana Lima 40+35+30 = 105
   - Bo 25+30+14 = 69
   - Dee 31+18+20 = 69
   - Eli 8+27+3 = 38
   - Carla de Souza 12+45 = 57
   - Femi Okafor 22+9 = 31
   So `lib/merge.sh` and `lib/load.sh` produce correct data. The bug is not in aggregation.
4. **Pipeline context:** `bin/leaderboard.sh:8-12` chains `load.sh | merge.sh | rank.sh | format.sh`. `merge.sh:3-6` uses awk with `-F'\t'` and emits `name\ttotal` with `for (p in pts)`, so its output order is unspecified. That's fine because rank.sh is supposed to define the order, but it means the bug only shows up in the sort step.
5. **Tie-break:** `rank.sh:3` also specifies `-k1,1` as the tie-breaker. The README (`README.md:9`) says "from most to fewest points", and the tie order is not documented. The current tie order (Bo before Dee, both 69) is alphabetical, which is what the comment in `rank.sh:2` says ("ties keep alphabetical order").
6. `lib/format.sh:3` prints `%-22s`, so names longer than 22 chars would be misaligned. Not related to the reported bug.

## Hypotheses
- **H1 (strong, consistent with all evidence):** The fix belongs in `lib/rank.sh:3`: make sort use a tab field separator, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `sort -t $'\t'` if the shell supports it; `#!/bin/sh` means use printf). Test: after the change, `sh repro.sh` should print, in order: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31 (ties alphabetical).
- **H2 (less likely):** Could also be fixed upstream by having `merge.sh` output something other than tab-delimited, but that would break the documented contract with `load.sh`. Not recommended.

## Open questions
- Whether `sort` on this macOS version treats `-t` with a literal tab correctly in a `sh` script. Expected to work; not tested because I was asked not to change files and the repro is read-only. The next agent should verify by running `sh repro.sh` after the fix.
- Whether the intended tie-break is alphabetical (per comment) or something else. The comment says alphabetical, so the current behaviour is probably intended.

## Where to look first
1. `lib/rank.sh:3` — the sort key. Direct cause of the bug.
2. `bin/leaderboard.sh:8-12` — pipeline wiring, to confirm the tab-separated contract between stages.
3. `lib/merge.sh:6` — output format `printf "%s\t%d\n"`, which is the tab delimiter rank.sh should use.

## Not examined
- `.git` history: only the single commit `5e92dd4` was present; I did not diff against earlier versions.
- Whether `sort` ignores locale and handles non-ASCII names; all current names are ASCII.
- Did not run any test suite (none found in the file list).
- `results/*.txt` headers (`# week 48: ...`) were skipped by `load.sh` as comments; confirmed by the fact that totals match, not by re-reading the sed script in depth.
