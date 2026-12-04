# Findings: weekly leaderboard out of order

## Summary

The totals are correct; the ordering is wrong. `lib/rank.sh` sorts tab-separated `name<TAB>points` lines with a plain `sort -k2,2nr`, which splits fields on whitespace, not tabs. Any name containing a space (Ana Lima, Carla de Souza, Femi Okafor) makes the sort key the wrong text, so those players are compared as if they had 0 points. Fix belongs in `lib/rank.sh` (field separator), not in `merge.sh` or `format.sh`.

## Observations

1. **Root cause, `lib/rank.sh:3`:**
   `sort -k2,2nr -k1,1`
   There is no `-t` option. `sort` uses whitespace as the default field separator, so for the line `Ana Lima<TAB>105` field 1 is `Ana`, field 2 is `Lima<TAB>105`, and `-k2,2nr` numerically reads `Lima` as 0. `Bo<TAB>69` has no spaces, so its key 2 is `69` and sorts correctly. Header comment at `lib/rank.sh:2` says "Order players by points, most first; ties keep alphabetical order", which is the intended behaviour the code does not deliver for multi-word names.

2. **Reproduced.** Stage-by-stage output (`cat results/*.txt | sh lib/load.sh | sh lib/merge.sh | sh lib/rank.sh | cat -v`):
   ```
   Bo	69
   Dee	69
   Eli	38
   Ana Lima	105
   Carla de Souza	57
   Femi Okafor	31
   ```
   `sh repro.sh` gives the same order (Bo, Dee, Eli, Ana Lima 105, Carla 57, Femi 31). Ana Lima, Carla and Femi are sorted by name at the bottom of the sort's ties, which matches the 0-key hypothesis: "Lima", "de" and "Okafor" are non-numeric.

3. **Totals are correct** (checked by hand against `results/*.txt`): Ana Lima 40+35+30=105, Bo 25+30+14=69, Dee 31+18+20=69, Carla 12+45=57, Eli 8+27+3=38, Femi 22+9=31. So `lib/load.sh`, `lib/merge.sh` and `lib/format.sh` are not the cause of the wrong ranking.

4. **`lib/merge.sh:6`:** `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   Awk's `for (p in pts)` order is unspecified, which is why merge output is unsorted (observed: Bo, Carla, Eli, Femi, Dee, Ana). This is fine only because `rank.sh` is expected to impose the order; it means the bug is fully masked for any single-word-name input and surfaces only with spaces.

5. **`lib/load.sh:6`** strips the `Name: points` colon into a tab (`s/...\1$tab\2/`), so names keep internal spaces and the tab separator is reliable up to `rank.sh`. Confirmed with `head -3` output showing `Ana Lima<TAB>40`.

6. **`lib/format.sh:3`:** `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`
   Uses tab separation correctly. It prints in input order, so it inherits whatever order `rank.sh` produces. Not a cause.

## Hypotheses

- **H1 (strong, supported by evidence):** the sort key bug in `rank.sh`. Test: change the sort to specify a tab separator (for example `sort -t"$(printf '\t')" -k2,2nr -k1,1`, or use `-t` with a literal tab) and rerun `sh repro.sh`. Expected: Ana Lima 105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31. Tie-break by name (Bo before Dee) still holds.
- **H2 (less likely):** locale-dependent collation could change tie order (Bo vs Dee), but the key issue is H1, and the tie ordering is already alphabetical here.

## Open questions

- Whether the intended tie-break is alphabetical by full name (current `-k1,1` is whitespace-split, so with spaces it sorts by first word only, e.g. "Ana" vs "Anna"). With tab as separator, `-k1,1` will compare the full name field, which is probably what's wanted. Next agent should confirm if any tie involves two multi-word names.
- Whether `sort` on the target platform (macOS BSD sort) behaves identically with `-t` and a literal tab. Not tested with a fix applied.

## Where to look first

- `lib/rank.sh:3`: the sort command with no `-t`. This is the bug.
- `bin/leaderboard.sh:8-12`: the pipeline order (load, merge, rank, format). Confirms rank runs on merged `name<TAB>points` lines.
- `lib/merge.sh:6`: unordered awk output; explains why the input to rank is out of order, but no change is needed here.

## Not examined

- `results/*.txt` contents beyond the three files (only chess, go, shogi exist; `*.txt` glob covers them all).
- `README.md` and git history beyond the single commit `ca5698d task t2_unnamed`. Not needed to locate the defect.
- No file in the repository was modified. No fix was applied or tested in place; the fix hypothesis was reasoned from the pipeline, not run.
