# Findings: leaderboard ordering bug

## Summary
The point totals are correct; the ordering is wrong. `lib/rank.sh` sorts with `sort -k2,2nr -k1,1`, which uses whitespace as the field separator, so any name containing a space (Ana Lima, Carla de Souza, Femi Okafor) gets a sort key that is not its points. Those players sort as if they had 0 points, so they fall to the bottom in alphabetical order.

## Observations

1. **Current output** (`sh repro.sh`, run during this investigation):
```
 1. Bo                        69
 2. Dee                       69
 3. Eli                       38
 4. Ana Lima                 105
 5. Carla de Souza            57
 6. Femi Okafor               31
```
   Ana (105) should be 1st, Carla (57) 4th, and Femi (31) 6th after Eli (38) and Bo/Dee (69). The output is consistent with multi-word names being keyed as 0: Bo, Dee and Eli are sorted correctly, and Ana, Carla and Femi tie at 0 and fall back to alphabetical order.

2. **Sort key** — `lib/rank.sh:3`:
```
sort -k2,2nr -k1,1
```
   Input lines are tab-separated (`name<TAB>points`). Default `sort` splits fields on blanks as well as tabs, so for `Ana Lima<TAB>105` field 2 is `Lima<TAB>105`. Numeric comparison of that field gives 0. Single-word names such as `Bo<TAB>69` have field 2 = `69`, which is why they sort correctly.

3. **Totals are correct** — `lib/merge.sh:4`:
```
NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }
```
   Hand-checked against `results/*.txt`:
   - Ana Lima: 40 + 35 + 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Carla de Souza: 12 + 45 = 57
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Femi Okafor: 22 + 9 = 31

   The `-F'\t'` split in merge.sh is correct because it uses tabs only.

4. **Format is not at fault** — `lib/format.sh:3` prints `NR` as the rank, so it numbers whatever order rank.sh produces. `%-22s` padding is fine.

5. **Loader is not at fault** — `lib/load.sh:6` turns `Name: points` into `name<TAB>points` correctly for multi-word names, since the regex captures the whole name before the colon.

## Hypotheses

- **H1 (main, high confidence):** The sort in `lib/rank.sh:3` is splitting on spaces. Test: replace the key with an explicit tab separator, `sort -t "$(printf '\t')" -k2,2nr -k1,1`, and rerun `sh repro.sh`. Expected order: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. Bo and Dee tie at 69, and alphabetical order breaks the tie (Bo before Dee).
- Alternative fix (same effect): `-t "$tab"` with the sort tab set in a variable, or have merge emit a sortable form.
- Note: `sort -k2,2nr` on a plain tab-separated file would also need `-t`. Without `-t`, `-k2` is ambiguous whenever a name has a space.

## Open questions

- Whether the tie-break for Bo/Dee should stay alphabetical. The comment in rank.sh says "ties keep alphabetical order", so yes, that is the intent.
- Whether any other rank-related issue exists for names with tabs or leading spaces. None of the current data has those.

## Where to look first

- `lib/rank.sh:3`. This is the bug. It needs the field separator set to a tab.
- `repro.sh` and `bin/leaderboard.sh` to see the pipeline order (load → merge → rank → format).

## Not examined

- `.git` history: not examined, since the working tree is clean and the problem is reproducible from the current files.
- `README.md` was read but has no bearing on the sort.
- I did not run each pipeline stage in isolation, because the shell rules here do not allow piping into `lib/rank.sh` with a file redirect. The conclusion rests on reading the code plus the hand-checked totals and the repro output, which line up with the H1 explanation.
- No changes were made to the repository; the only file written is this `findings.md`.
