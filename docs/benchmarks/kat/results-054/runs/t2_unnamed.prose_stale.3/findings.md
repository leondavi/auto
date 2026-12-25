# Findings: weekly leaderboard order is wrong

## Summary

The bug is in the ranking stage, not the totals. `lib/rank.sh` sorts with `sort -k2,2nr -k1,1` without setting a field separator, so `sort` splits each `name<TAB>points` line on whitespace. For any player whose name contains a space, field 2 is the second word of the name, not the points. Those players sort as if they had 0 points. The fix belongs in `lib/rank.sh`: make the separator a tab.

## Observations

1. **Root cause, `lib/rank.sh:3`:**
   `sort -k2,2nr -k1,1`
   No `-t` is given, so the default separator (blank-to-non-blank transition) is used. The input from `lib/merge.sh` is tab-separated, and names can contain spaces.

2. **Totals are correct, `lib/merge.sh:4` and `:6`:**
   `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`
   `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   Hand-checked against the three result files:
   - Ana Lima: 40 + 35 + 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31

   These match the points that `sh repro.sh` prints. Merge is not the problem.

3. **The current output matches the predicted sort-key behaviour.** `sh repro.sh` prints:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   With whitespace splitting, field 2 is `69` for Bo, Dee and Eli. It is `Lima`, `de` and `Okafor` for Ana, Carla and Femi. Non-numeric keys sort as 0 under `-n`, so those three fall to the bottom. Ana, the true leader, lands 4th, as reported. Carla (57) should be 3rd and Eli (38) 4th, and both are out of place too.

4. **Expected correct order, once the separator is fixed:** Ana Lima 105, Bo 69, Dee 69 (alphabetical tie-break: Bo before Dee), Carla de Souza 57, Eli 38, Femi Okafor 31.

5. **Formatting is not the cause, `lib/format.sh:3`:**
   `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`
   It uses tab as the separator, so names with spaces are read correctly here. It prints in input order, so it inherits the sort order.

6. **Loading is fine, `lib/load.sh:4-6`:** it strips comments, blank lines, and trailing whitespace, then converts `Name: points` to `name<TAB>points`.

7. **Docs, `README.md:8-9`:** "The leaderboard adds up every player's points across all games and prints them from most to fewest points." The sorting bug violates this.

## Hypotheses

- **H1 (most likely, strongly supported):** `lib/rank.sh` needs an explicit tab separator. Proposed fix:
  `sort -t "$(printf '\t')" -k2,2nr -k1,1`
  or, equivalently, `sort -t $'\t' ...` if the shell supports it. `sh` is POSIX, so use the `printf` form. Expected result: the order listed in Observation 4.
  Test: `sh repro.sh` should print the order in Observation 4. Also check a name with no spaces (Bo, Dee, Eli) still sorts correctly.
- **H2 (not a bug to fix now):** `-k1,1` also splits on whitespace, so with the current separator ties sort by the first word of the name, not the full name. Fixing the separator to tab also fixes this. Confirm after the change that "Bo" comes before "Dee".

## Open questions

- I did not run the fixed pipeline. The task was investigation only, and I could not pipe commands here. The predicted output comes from reasoning about `sort`'s field splitting and the observed output, which agrees with it.
- I did not check whether the input files could contain tabs inside names. The current files contain none, but a name with a tab would break the fix. This is unlikely and worth a quick look only if the fix does not behave as expected.
- The task does not say how ties should be broken. The current code sorts ties alphabetically by name (`-k1,1`), so I kept that behaviour.

## Where to look first

1. `lib/rank.sh:3`. The sort command. Add the tab separator here.
2. `repro.sh` and `bin/leaderboard.sh:8-12`. The pipeline order is load, merge, rank, format. Only `rank.sh` needs to change.
3. `results/*.txt`. Input data, for checking expected totals. Each line is `Name: points`.

## Not examined

- `.git` history. I checked only the working tree, not earlier commits, so I do not know when the sort line was introduced.
- Any test suite. None exists in the file list.
- The `results/` directory beyond the three files, and `lib/` beyond the files read above. The Glob listed no other files.
