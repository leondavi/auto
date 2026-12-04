# Findings: weekly leaderboard order is wrong

## Summary

The totals are correct; the ordering is wrong. `lib/rank.sh` sorts with `sort -k2,2nr -k1,1` and no field separator, so `sort` splits on whitespace, not the tab that `load.sh` emits. Any name containing a space (Ana Lima, Carla de Souza, Femi Okafor) is sorted by its second word, which is not a number, so it gets key 0 and sinks to the bottom. The fix belongs in `lib/rank.sh`, line 3: sort with an explicit tab separator.

## Observations

1. **Root cause, `lib/rank.sh:3`:**
   `sort -k2,2nr -k1,1`
   No `-t` is given, so the default field splitting applies (blank to non-blank transitions). For `Ana Lima<TAB>105`, field 1 is `Ana`, field 2 is `Lima`, and field 3 is `105`. The numeric key `Lima` evaluates to 0.
   Confirmed by running the stage alone on tab-separated input:
   ```
   printf 'Ana Lima\t105\nBo\t69\nDee\t69\nCarla de Souza\t57\nEli\t38\nFemi Okafor\t31\n' | sh lib/rank.sh
   Bo	69
   Dee	69
   Eli	38
   Ana Lima	105
   Carla de Souza	57
   Femi Okafor	31
   ```
   Correct order would be Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.

2. **Reproduced output of `sh repro.sh`:**
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Ana Lima is 4th, as reported. Carla de Souza (57) is 5th, below Eli (38), which is also wrong. Only the single-word names are ordered correctly.

3. **Totals are correct, `lib/merge.sh:4` and `:6`:**
   `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }` and `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   Hand-summed from `results/*.txt`: Ana Lima 40+35+30=105, Bo 25+30+14=69, Carla de Souza 12+45=57, Dee 31+18+20=69, Eli 8+27+3=38, Femi Okafor 22+9=31. The merge output matches these. The sums are fine.

4. **Merge output order is arbitrary, `lib/merge.sh:6`:**
   `for (p in pts)` has no defined order. That is harmless only because `rank.sh` is supposed to impose the order. It is a secondary concern, not the bug.

5. **Tie-break is intentional, `lib/rank.sh:2`:**
   `# Order players by points, most first; ties keep alphabetical order.`
   Bo and Dee tie at 69 and appear alphabetically. That matches the stated intent. Keep it.

6. **Loader is fine, `lib/load.sh:6`:**
   `s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/`
   It produces `name<TAB>points` with spaces preserved (verified with `od -c`: `A n a   L i m a \t 4 0`). The input side is fine.

7. **Formatter is fine, `lib/format.sh:3`:**
   `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`
   It uses a tab separator, so names with spaces are handled. Its output is consistent with its input order.

## Hypotheses

- **H1 (strong, the cause):** The sort key in `lib/rank.sh:3` ignores the tab delimiter. Test: `printf 'Ana Lima\t105\n...' | sh lib/rank.sh`. The result above already shows it.
- **Candidate fix:** `sort -t "$(printf '\t')" -k2,2nr -k1,1`, or equivalently a literal tab in the `-t` argument. `load.sh` already defines `tab=$(printf '\t')` in its own script, so the same idiom fits. Use `-t` with a real tab, not a space, and not a regex.
- **Verify the fix:** After the change, `sh repro.sh` should print Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. Also check that a name with a tab-free single word still sorts correctly. Note that `sort -k1,1` will then compare the whole name field, which is the intended tie-break.

## Open questions

- None that block the fix. I did not confirm the exact `sort` locale behaviour on this machine. For names with non-ASCII characters, `-k1,1` tie-breaks depend on the locale, but the test data only has ASCII names.

## Where to look first

1. `lib/rank.sh:3` is the bug. Change the `sort` invocation to use `-t` with a tab.
2. `repro.sh` and `bin/leaderboard.sh` show the pipeline order: load, merge, rank, format. Nothing else needs to change.
3. `results/*.txt` is the input data, used only to hand-check totals.

## Not examined

- `README.md`: read it. It describes the intended behaviour (most to fewest points), which matches the findings.
- Locale and `sort` implementation differences (BSD `sort` on macOS was used for all runs). The fix uses only standard `-t` and `-k` options, which BSD and GNU `sort` both support.
- No files in the repository were modified. The only file created is this `findings.md`.
