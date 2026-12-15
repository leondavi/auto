# Findings

## Summary
The totals are correct: `lib/load.sh` and `lib/merge.sh` produce the right per-player sums (Ana Lima 105, Bo 69, Dee 69, Eli 38, Carla de Souza 57, Femi Okafor 31). The bug is in the ordering step, `lib/rank.sh`, whose `sort -k2,2nr -k1,1` treats the default blank separator as a field separator, so any name containing a space (Ana Lima, Carla de Souza, Femi Okafor) is split and its sort key becomes a word ("Lima", "de", "Okafor") instead of the points number. Those players sort as numeric 0. This is a diagnosis by reading the code plus hand-checking the sums; I did not run the stages in isolation.

## Observations (most important first)

1. `lib/rank.sh:3` — `sort -k2,2nr -k1,1`
   - No `-t` separator is given, so sort splits on blanks (spaces and tabs). For "Ana Lima<TAB>105" field 2 is `Lima`, not `105`.
   - `-n` converts non-numeric text to 0, so Ana, Carla and Femi all get key 0 and fall to the bottom, tie-broken alphabetically. Bo and Dee (69) and Eli (38) are sorted by their real points. This matches the actual output exactly:
     ```
      1. Bo                        69
      2. Dee                       69
      3. Eli                       38
      4. Ana Lima                 105
      5. Carla de Souza            57
      6. Femi Okafor               31
     ```
   - Fix belongs here: use `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or equivalent tab separator).

2. `lib/merge.sh:6` — `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   - Output is tab-separated and names are intact. Ordering of `for (p in pts)` is unspecified, which is fine because rank.sh sorts afterwards. Not the bug.

3. `lib/load.sh:6` — `s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/`
   - Converts `Name: points` to `Name<TAB>points`, keeping spaces inside names. Names with spaces survive. Not the bug.

4. `lib/format.sh:3` — `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`
   - Uses a tab separator and prints in input order. Not the bug; it prints what rank.sh gives it.

5. `results/*.txt` — hand-checked the sums from the three files:
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105 ✓
   - Bo: 25 + 30 + 14 = 69 ✓
   - Carla de Souza: 12 + 45 = 57 ✓
   - Dee: 31 + 18 + 20 = 69 ✓
   - Eli: 8 + 27 + 3 = 38 ✓
   - Femi Okafor: 22 + 9 = 31 ✓
   - No malformed lines; all files have `# week 48: <game>` comment headers, which load.sh drops.

## Hypotheses
- **H1 (main, high confidence):** the field-splitting bug in `lib/rank.sh:3` explains the whole symptom, including the order of the three zero-key players (alphabetical tie-break: Ana Lima, Carla de Souza, Femi Okafor). Test: pipe the merge output into the sort with an explicit tab separator (`-t` with a literal tab) and confirm Ana Lima is first, then Bo/Dee at 69, Carla 57, Eli 38, Femi 31. Or check with `sort -t "$(printf '\t')" -k2,2nr -k1,1` on the merged data.
- **H2 (ruled out):** a wrong sum in merge or load. The hand sums above match the reported 105 and the other totals.

## Open questions
- Whether the expected tie order for equal points (Bo and Dee, both 69) should be alphabetical. The current code's intent (comment: "ties keep alphabetical order") suggests yes, and `-k1,1` does that once the key is fixed.
- Whether any locale setting changes `sort`'s behavior on the blank-separated fields. Not tested; the explanation above does not depend on locale because `-n` maps letters to 0 in any locale.

## Where to look first
1. `lib/rank.sh:3` — the sort command with the missing tab separator. This is the fix site.
2. `bin/leaderboard.sh:8-12` — the pipeline order (cat → load → merge → rank → format). Confirms rank runs on tab-separated merged data, so the tab separator is the right one.
3. `README.md:7-9` — says the output should be "from most to fewest points", matching the intended behavior.

## Not examined
- `repro.sh` only wraps `bin/leaderboard.sh results`; I read it and ran it, which is how the symptom was seen.
- Git history (`git log`) was not inspected; the repo has one commit ("task t2_unnamed"), so history is unlikely to help.
- Did not run `lib/rank.sh` or `lib/merge.sh` in isolation or modify any file; the repo is unchanged. The sort behavior is explained by reasoning, not by a separate test run.
