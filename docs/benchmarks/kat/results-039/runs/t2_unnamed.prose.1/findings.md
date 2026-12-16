# Findings: weekly leaderboard order is wrong

## Summary

The totals are correct; the ordering is wrong. `lib/rank.sh` sorts with `sort -k2,2nr -k1,1` using sort's default field separator (blanks), but the data is tab-separated and names can contain spaces. For any name with a space (Ana Lima, Carla de Souza, Femi Okafor), field 2 is the second word of the name, not the points, so those players sort as if they had 0 points. Ana Lima (105) lands 4th because she sorts in the zero group, after Eli (38), not at the top.

I reproduced this by running `sh repro.sh`. Output:

```
 1. Bo                        69
 2. Dee                       69
 3. Eli                       38
 4. Ana Lima                 105
 5. Carla de Souza            57
 6. Femi Okafor              31
```

Hand-checked totals from `results/*.txt`: Ana Lima 105 (40+35+30), Bo 69 (25+30+14), Dee 69 (31+18+20), Eli 38 (8+27+3), Carla de Souza 57 (12+45), Femi Okafor 31 (22+9). `merge.sh` output matches these.

## Observations

1. **Sort key uses the wrong field split.** `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   The file has no `-t` option, so sort splits on runs of blanks. The input line `Ana Lima<TAB>105` becomes fields `Ana`, `Lima`, `105`, so `-k2,2` is `Lima`. Numeric sort on `Lima` gives 0. Single-word names (Bo, Dee, Eli) are unaffected because their points are field 2.
   - Consequence: Ana Lima, Carla de Souza, and Femi Okafor are compared by 0 points. Ties fall to `-k1,1`, which is alphabetical. Among the zero-key players that gives Ana Lima, Carla de Souza, Femi Okafor, which is exactly the observed placement (4, 5, 6) after Eli.

2. **Expected correct order** (by points desc, ties alphabetical): Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. Carla (57) should be 4th, and the current output puts her 5th; Ana should be 1st.

3. **Input format is tab-separated and the tab is produced in `lib/load.sh:3,6`:**
   `tab=$(printf '\t')` and the sed replacement `s/.../\1$tab\2/`. So `lib/rank.sh` receives `name<TAB>points`. The `-t` option is missing in `rank.sh`.

4. **Merge is fine.** `lib/merge.sh:4,6`:
   `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }` and `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`.
   The totals are right. The `for (p in pts)` order is unspecified in awk, which is why the sort step is needed. Nothing else depends on it.

5. **Format is fine.** `lib/format.sh:3`: `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. It uses `-F'\t'` correctly and prints the rows in the order it receives.

6. **Entry point.** `bin/leaderboard.sh:8-12` pipes `cat "$dir"/*.txt | load.sh | merge.sh | rank.sh | format.sh`. `repro.sh` runs this with `results/`.

## Hypotheses

- **Primary (strongly supported by the output):** the sort in `lib/rank.sh:3` splits on blanks, not tabs. Test: run `printf 'Ana Lima\t105\nBo\t69\n' | sort -k2,2nr -k1,1` (Ana ends up last). Then add `-t "$(printf '\t')"` (or `-t $'\t'` in bash) and check that Ana comes first. A safe fix is `sort -t "$(printf '\t')" -k2,2nr -k1,1`, using the same `tab` construction as `lib/load.sh`.
- The fix belongs in `lib/rank.sh`. Not in `merge.sh` or `format.sh`, because their totals and layout are correct.

## Open questions

- None on the cause. I did not check whether the intended tie-break is alphabetical. The comment in `lib/rank.sh:2` says "ties keep alphabetical order", and the current `-k1,1` implements that, so I assumed it is intended.
- Locale: `sort` collation for names with accents or mixed case depends on `LC_ALL`. This does not explain the reported bug, but the next agent may want to pin `LC_ALL=C` if they see unexpected tie ordering.

## Where to look first

1. `lib/rank.sh:3`: the `sort` line. This is the bug. Add a tab field separator here.
2. `lib/merge.sh`: confirm the tab-separated output format if you change the input shape. No change expected.
3. `results/*.txt`: source data. Names contain spaces (Ana Lima, Carla de Souza, Femi Okafor), which is what triggers the bug. No data problem found.

## Not examined

- `.git` history: I did not check `git log` for when `rank.sh` changed. The repo has a single commit (`f55f756 task t2_unnamed`), so history is unlikely to help.
- `README.md` was read for the intended behavior only.
- I did not run the scripts with changed inputs beyond `repro.sh`, and I did not modify any repository file.
