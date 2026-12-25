# Findings: weekly leaderboard out of order

## Summary

The totals are correct; the ordering is wrong. `lib/rank.sh` sorts with the default whitespace field separator, but the records are tab-separated and names contain spaces, so `-k2` picks the wrong field for every multi-word name. Players with a space in their name (Ana Lima, Carla de Souza, Femi Okafor) get a sort key of 0 or a word from the name, and fall out of place. Fix belongs in `lib/rank.sh`.

## Observations

1. **Current output (`sh repro.sh`)**, verified by running it:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Totals are correct when checked by hand against `results/*.txt` (Ana 40+35+30=105, Bo 25+30+14=69, Dee 31+18+20=69, Eli 8+27+3=38, Carla 12+45=57, Femi 22+9=31).

2. **The sort command** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   No `-t` is given, so fields are split on runs of blanks. The input from `lib/merge.sh` is `name<TAB>points`, so for "Bo<TAB>69" field 2 is `69` (correct), but for "Ana Lima<TAB>105" field 2 is `Lima` and field 3 is `105`.

3. **Why the order comes out as shown.** With `-n`, non-numeric key `Lima`/`de`/`Okafor` compares as 0. So the 0-key rows (Ana Lima, Carla de Souza, Femi Okafor) sort after the numeric 69/69/38 rows and are tie-broken alphabetically by `-k1,1`. That matches the output exactly: Bo, Dee, Eli, then Ana Lima, Carla de Souza, Femi Okafor. Ana Lima (105, the top score) lands 4th only because her key is 0 and she sorts alphabetically among the zero-key rows.
   Expected correct order: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.

4. **The comment says the intent**, `lib/rank.sh:2`:
   `# Order players by points, most first; ties keep alphabetical order.`
   So the intent is points descending, then name ascending, and the script does not implement it for names with spaces.

5. **Input format is tab-separated**, `lib/load.sh:6`:
   `s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/`
   It writes `name` then a literal tab (`$tab`, from `tab=$(printf '\t')` at `lib/load.sh:3`) then the points.

6. **Merge is fine**, `lib/merge.sh:4`: `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }` uses `-F'\t'`, so names with spaces are kept whole. Its output is unordered (`for (p in pts)` at `lib/merge.sh:6`), which is why the sort step matters.

7. **Format is fine**, `lib/format.sh:3`: `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'` uses tab as separator and prints in input order.

## Hypotheses

- **H1 (strong, consistent with all evidence):** the sort key is wrong because `sort` splits on whitespace. Fix: give `sort` a tab separator, e.g. in `lib/rank.sh`:
  `tab=$(printf '\t')` then `sort -t "$tab" -k2,2nr -k1,1`
  (The `tab` variable pattern mirrors `lib/load.sh:3`.) I have not run this fix; the next agent should run `sh repro.sh` and check the output against the expected order above.
- **H2 (ruled out):** `merge.sh` summing is wrong. Totals match hand calculation.
- **H3 (ruled out):** `format.sh` reorders rows. It uses `NR`, no sorting.

## Open questions

- I could not run the sort step in isolation (pipes are refused in this run), so H1 is established by reasoning plus the exact match of the broken output, not by a direct test of `sort`.
- Whether `sort` on the grader's platform (macOS BSD sort, as here) treats `-t` the same way: standard POSIX, expected to be fine, but untested beyond `sh repro.sh`.

## Where to look first

1. `lib/rank.sh:3` — the sort line. This is the fix location.
2. `lib/load.sh:6` and `lib/merge.sh:4` — confirm the tab-separated format the sort must split on.
3. `README.md` — says the board is "from most to fewest points"; the fix should not change that.

## Not examined

- `.git` history: looked only at the file list (one commit, `4c62702 task t2_unnamed`). Did not check for a previous working version of `rank.sh`.
- `results/` beyond the three game files: none exist (confirmed via glob).
- No file in the repository was modified. `repro.sh` was run once (read-only).
