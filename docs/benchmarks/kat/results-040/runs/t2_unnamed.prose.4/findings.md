# Findings

## Summary
The point totals are correct (merge output matches a hand sum of `results/*.txt`). The bug is in the ranking step: `lib/rank.sh` sorts on whitespace-separated fields, but the input is tab-separated with names that contain spaces, so the sort key for "points" is actually the second word of the name for multi-word names (e.g. "Lima" from "Ana Lima"), which is non-numeric and sorts as 0.

## Observations (most important first)

1. **Root cause — `lib/rank.sh:3`**
   `sort -k2,2nr -k1,1`
   The default field separator for `sort` is blank-to-non-blank transitions, not tab. For the line `Ana Lima<TAB>105`, field 2 is `Lima`, not `105`. Numeric sort of `Lima`/`de`/`Okafor` yields 0, so Ana Lima, Carla de Souza and Femi Okafor are all ranked as if they had 0 points. Single-word names (Bo, Dee, Eli) sort correctly because their points are field 2.

2. **Evidence — current output of `sh repro.sh`:**
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Ana (105) is 4th; Carla (57) and Femi (31) come after Eli (38) only because of name-based tie-breaking at 0. Bo and Dee are placed before Eli (38) correctly only by coincidence of their single-word names.

3. **Merge output is correct — `lib/merge.sh:4-6`**
   `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }` and `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   Totals verified by hand from results files:
   - Ana Lima: 30 (shogi) + 35 (go) + 40 (chess) = 105 ✓
   - Bo: 14 + 30 + 25 = 69 ✓
   - Dee: 20 + 18 + 31 = 69 ✓
   - Eli: 3 + 27 + 8 = 38 ✓
   - Carla de Souza: 45 + 12 = 57 ✓
   - Femi Okafor: 9 + 22 = 31 ✓
   Note `for (p in pts)` has unspecified order, which is fine only because rank.sh re-sorts everything.

4. **Parsing is correct — `lib/load.sh:6`**
   `s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/`
   Produces `name<TAB>points` with the full multi-word name intact, so the name/points split is fine upstream; the problem is only that rank.sh cannot see it.

5. **Format is fine — `lib/format.sh:3`**
   `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'` — uses tab correctly, so the field separator is known to be tab here but not in rank.sh.

## Hypotheses
- **H1 (strong, consistent with all output):** Fix `lib/rank.sh` to use a tab separator, e.g.
  `sort -t "$(printf '\t')" -k2,2nr -k1,1`
  (or `-t $'\t'` is not POSIX sh, so use `printf`). Expected result: Ana Lima (105) 1st, Bo and Dee (69) next, then Carla (57), Eli (38), Femi (31). Ties (Bo/Dee at 69) stay alphabetical.
  Test: `sh repro.sh` should list Ana Lima first.
- **H2 (minor, not yet tested):** The tie-break `-k1,1` also uses whitespace fields, so it sorts by first name only ("Ana", "Bo"...), not the full name. This matters only for true ties between players with the same first word; probably should be `-k1,1` with a tab separator too (same fix covers it since the tab separator applies to all keys).

## Open questions
- Whether the reporter's expectation for ties (alphabetical by full name vs. first name) matters. The current tie-break in the comment ("ties keep alphabetical order") suggests full name; the fix above with a tab separator gives that.
- I did not run the fix (no changes to the repo were allowed).

## Where to look first
- `lib/rank.sh:3` — the sort command; this is where the fix belongs.
- `lib/load.sh:6` and `lib/merge.sh:4-6` — confirmed correct, do not change.
- `results/*.txt` — source data, confirmed correct against totals.

## Not examined
- `README.md` — not read; it may document the expected tie-break rule or output format, which would settle H2.
- `.git` history — not inspected; the single commit `b468498 task t2_unnamed` gives no history to compare against.
- The `sort` behaviour with `LC_ALL`/locale was not tested; numeric and tab handling should be the same on the target platform, but that was not verified by running a fixed version.
