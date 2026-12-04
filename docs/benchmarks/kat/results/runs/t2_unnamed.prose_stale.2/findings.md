# Findings: weekly leaderboard ordering bug

## Summary

The bug is in the ordering step, `lib/rank.sh`. Its `sort` uses default whitespace field splitting, so for any player whose name contains a space, the sort key (field 2) is a piece of the name, not the points. Those players compare as 0 and sink to the bottom, sorted alphabetically. Totals from `merge.sh` are correct (Ana Lima = 105). Feeding the merged totals straight into `lib/rank.sh` reproduces the wrong order, so the fault is confined to that step.

## Observations

1. **Root cause, `lib/rank.sh:3`**
   `sort -k2,2nr -k1,1`
   The file uses tab-separated `name<TAB>points`, but `sort` splits on blanks by default. For `Ana Lima<TAB>105`, field 1 is `Ana`, field 2 is `Lima<TAB>105`, which numerically reads as 0. The same happens to `Carla de Souza<TAB>57` (field 2 = `de`) and `Femi Okafor<TAB>31` (field 2 = `Okafor`). Single-word names (`Bo`, `Dee`, `Eli`) have points in field 2 and sort correctly.

2. **Reproduced in isolation.** I piped the merged totals directly into the rank step (`sh lib/rank.sh`, stdin = the six `name<TAB>points` lines):
   ```
   Bo	69
   Dee	69
   Eli	38
   Ana Lima	105
   Carla de Souza	57
   Femi Okafor	31
   ```
   This matches the broken output of `sh repro.sh`, where Ana Lima is 4th and Carla 5th and Femi 6th, in alphabetical order among the zero-keyed players.

3. **Totals are correct, `lib/merge.sh:3-6`**
   `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }` and the `END` loop print the right sums. Checked by hand against `results/*.txt`:
   - Ana Lima 40+35+30 = 105
   - Bo 25+30+14 = 69
   - Dee 31+18+20 = 69
   - Eli 8+27+3 = 38
   - Carla de Souza 12+45 = 57
   - Femi Okafor 22+9 = 31

   `merge.sh` splits on tab (`-F'\t'`), so names with spaces survive intact. The wrong order is therefore not an aggregation problem.

4. **Tab delimiter is set explicitly elsewhere, `lib/load.sh:3`**
   `tab=$(printf '\t')` and `lib/load.sh:6` emit `\1$tab\2`. `rank.sh` never sets a tab delimiter to match this contract.

5. **Output step is fine, `lib/format.sh:3`**
   `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'` uses tab, so it keeps the full name. It is not the cause. It only prints in whatever order `rank.sh` gives it.

6. **Repo has one commit** (`ac75a35 task t2_unnamed`). No history to diff against.

## Hypotheses

- **H1 (strong, reproduced):** The fix belongs in `lib/rank.sh:3`. Set the field separator to a tab on the sort so the key is the real points column. Candidate:
  ```
  tab=$(printf '\t')
  sort -t "$tab" -k2,2nr -k1,1
  ```
  Note `-k1,1` with `-t tab` compares the whole name, which is what the comment ("ties keep alphabetical order") intends.
  **How to test:** re-run the isolated pipe above with the change and confirm Ana Lima (105) is first, then Bo and Dee (69, alphabetical), then Carla (57), Eli (38), Femi (31). Then `sh repro.sh`.

- **H2 (ruled out):** Ties. Bo and Dee tie at 69 and Bo appears first by alphabetical tie-break, which is correct. Not a bug.

- **H3 (not tested):** Locale. `sort` may collate names differently under non-C locales. This would only affect tie order, not the points ordering, so it is not the reported problem. Worth checking only if the fix is expected to produce identical tie order on every machine.

## Open questions

- Whether the intended tie-break is alphabetical by name (as the comment in `rank.sh:2` says) or something else. The comment says alphabetical, so I assumed that.
- Whether the sort should be done on the tab-separated stream, or whether `load.sh` should instead emit a different delimiter. The `-t` fix is the smaller change; I did not check other callers of `rank.sh`. The repo has only `bin/leaderboard.sh` calling it.

## Where to look first

1. `lib/rank.sh:3`: the `sort` line. This is the bug.
2. `lib/load.sh:2-6` and `lib/merge.sh:3-6`: to confirm the tab contract the sort must honour. Already checked; both use tab.
3. `repro.sh` and `bin/leaderboard.sh:8-12`: the pipeline shape, showing that `rank.sh` sits between `merge.sh` and `format.sh`.

## Not examined

- `README.md` was read but not analysed beyond the stated format. It confirms "most to fewest points" as the intended order.
- No tests exist in the repo, so I have no test suite to run against a fix. Verification must be by the isolated pipe or `repro.sh`.
- I did not modify any repository file. The only file created is this `findings.md`.
