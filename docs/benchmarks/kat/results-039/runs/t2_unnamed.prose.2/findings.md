# Findings: weekly leaderboard out of order

**Summary:** The totals are correct; the ordering is wrong. The sort step in `lib/rank.sh` splits fields on whitespace, but the input is tab-separated and player names contain spaces. For any name with a space (Ana Lima, Carla de Souza, Femi Okafor), the sort key `-k2,2` picks up part of the name instead of the points, so those players sort as if they had 0 points. The fix belongs in `lib/rank.sh`.

## Observations

1. **`lib/rank.sh:3`** (the only sort in the pipeline):
   `sort -k2,2nr -k1,1`
   The comment on line 2 says it orders "by points, most first; ties keep alphabetical order." The sort does not use a tab delimiter, so GNU/BSD `sort` uses default whitespace field splitting.

2. **Input format is tab-separated with names containing spaces.** `lib/merge.sh:6`:
   `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   So a line looks like `Ana Lima<TAB>105`. Under default field splitting, `Ana Lima<TAB>105` becomes field 1 = `Ana`, field 2 = ` Lima`, field 3 = `<TAB>105`. Field 2 is then `" Lima"`, which numeric sort (`n`) reads as 0. Same for `Carla de Souza` (field 2 = `" de"`) and `Femi Okafor` (field 2 = `" Okafor"`). Single-word names (Bo, Dee, Eli) have the points in field 2, so they sort correctly.

3. **The repro output matches this exactly.** `sh repro.sh` printed:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Bo, Dee, Eli are ordered by points (69, 69, 38). Ana Lima, Carla de Souza, and Femi Okafor all have a numeric key of 0, so they fall to the bottom in alphabetical order (`-k1,1`), regardless of their real totals (105, 57, 31).

4. **Totals are correct (so the bug is not in load/merge).** Summing `results/*.txt` by hand:
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Carla de Souza: 12 + 45 = 57
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Femi Okafor: 22 + 9 = 31

   These match the repro's numbers. `lib/load.sh:4-6` (the sed parser) keeps the full name including inner spaces, since the regex captures `.*[^[:space:]]` before the `:`, so names are intact going into merge.

5. **Format step is not the cause.** `lib/format.sh:3` (`printf "%2d. %-22s %5d\n", NR, $1, $2`) prints in input order with `-F'\t'`, so it handles spaced names correctly. The displayed names are right; only the order is wrong.

## Hypotheses

- **H1 (high confidence, reasoned from the code and checked against the output):** `sort` in `lib/rank.sh:3` needs an explicit tab delimiter, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `-t '	'` with a literal tab). With `-t`, field 1 is the whole name and field 2 is the points. This should fix Ana Lima (105 → 1st), Carla de Souza (57 → 4th), and Femi Okafor (31 → 6th).
  - Expected corrected order: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.
  - Test: `sh repro.sh` should show Ana Lima first and the lines above.
- **H2 (lower priority):** The `-k1,1` tie-break also uses default splitting. With `-t` set to tab, the name key is the full name, so ties (Bo/Dee at 69) sort alphabetically as the comment intends. Without `-t`, `-k1,1` only sorts on the first word, so tie order could also be wrong for names like "Ana Lima" vs "Ana Smith". Verify after the fix.
- **H3 (not a bug in the code, but a reason it's easy to miss):** Nothing in `README.md` mentions the tab format; `README.md:7-9` only says "one `Name: points` line per player." The tab is an internal format between stages.

## Open questions

- I did not run the fixed pipeline, because I was not allowed to change files and the commands that would test a fix (piping input into `sort`) are not in the allowed list. The fix is inferred from the code and from checking the output against hand-computed totals.
- Whether the target platform's `sort` (macOS/BSD here, Darwin) treats leading blanks the same as GNU sort. BSD sort uses the same default whitespace field rule, so I expect the same behavior, but I did not run it.
- Whether the intended tie-break is alphabetical by full name (as the comment says). I assumed yes.

## Where to look first

1. **`lib/rank.sh:3`**: the sort line. This is where the fix goes. Add a tab delimiter (`-t`) so the key is the points column and the name is the whole field.
2. **`lib/merge.sh:6`**: the output format that creates the tab-separated, space-containing names. Do not change this; it is the correct interface.
3. **`lib/load.sh:6`**: confirms names are kept intact. No change needed.

## Not examined

- **`.git` history** (only `2209525 task t2_unnamed` is in the status snapshot; I did not inspect the diff). Not needed to find the cause.
- **`bin/leaderboard.sh`** was read and is a plain pipeline; I did not trace its `set -eu` behavior, which doesn't affect the ordering.
- **Test scripts:** there are none in the repo, so there is nothing to run beyond `repro.sh`.
- **Locale-dependent sort behavior** (`LC_ALL`): not examined; it affects only character-order ties, not the numeric key.
