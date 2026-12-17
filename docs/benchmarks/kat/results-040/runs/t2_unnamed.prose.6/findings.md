# Findings

## Summary
The point totals are correct; the ordering is wrong. `lib/rank.sh` sorts on whitespace-separated fields, but names contain spaces, so the sort key for multi-word names is the second word of the name, not the points. Players with a space in their name (Ana Lima, Carla de Souza, Femi Okafor) get sorted as if their points were 0.

## Observations

1. **Cause (most important): `lib/rank.sh:3`**
   Quoted line:
   `sort -k2,2nr -k1,1`
   No `-t` is given, so `sort` uses default field splitting (blanks). The input from `lib/merge.sh` is `name<TAB>points`, but a name like `Ana Lima` splits into three fields: `Ana`, `Lima`, `105`. Then `-k2,2nr` sorts on `Lima` (numeric value 0), not on `105`.
   Also `-k1,1` tie-breaks on the first word only, not the full name.

2. **Totals are correct (checked by hand against `results/*.txt`):**
   - Ana Lima: 40 + 35 + 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31

   `lib/merge.sh:4-6` (awk summing by name with `-F'\t'`) produces these correctly, since it splits on tabs. The bug is downstream of merge.

3. **The printed output matches the hypothesis.** `sh repro.sh` gives Bo 69, Dee 69, Eli 38, Ana Lima 105, Carla de Souza 57, Femi Okafor 31. Bo, Dee and Eli have one-word names, so they sort correctly by points. Ana, Carla and Femi have two-word names, so they fall to the bottom with key 0, in first-word alphabetical order (Ana, Carla, Femi). Carla (57) lands 5th, and Ana (105) lands 4th.

4. **Reference, `lib/format.sh:3`:** `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. This is tab-aware and correct. The formatter assigns rank by input line order, so it inherits the wrong order from rank.sh.

## Hypotheses

- **H1 (strong, consistent with all output):** Adding `-t` with a literal tab to the sort in `lib/rank.sh:3` fixes it. For example: `tab=$(printf '\t'); sort -t "$tab" -k2,2nr -k1,1`. With `-t`, field 2 is the whole points value and field 1 is the whole name. Expected output: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.
  - Test: run `sh repro.sh` after the change and confirm Ana is 1st and Carla is 4th.
  - Note: `lib/load.sh` builds the `tab` variable the same way, so this follows an existing pattern.
- **H2 (less likely):** The tie-break should be on the full name. `-k1,1` with `-t` covers this. Without `-t`, `-k1,1` compares only `Bo` vs `Dee`, which happens to give the right result here but is wrong in general.

## Open questions

- Whether the intended tie-break for equal points is alphabetical by full name (assumed; the comment in rank.sh says "ties keep alphabetical order").
- I did not run any experiment that changes the sort, because only `sh repro.sh`, `sh bin/*`, `sh lib/*` and `awk` were permitted. The cause is inferred from reading the code and checking that the printed output matches. It was not confirmed by changing the sort and re-running.

## Where to look first

1. `lib/rank.sh:3`: the sort command with no `-t`. This is the fix location.
2. `lib/load.sh:3` and `lib/merge.sh` for context: the tab-delimited format between stages, and confirmation that merge is correct.
3. `results/*.txt`: the inputs, to check totals if needed.

## Not examined

- `.git` history: I did not check whether `lib/rank.sh` changed recently. The single commit is "task t2_unnamed", so history is unlikely to help.
- Locale effects on `sort`: not checked. Using `-t` should not depend on locale, but this was not tested.
- `README.md` says "prints them from most to fewest points", which matches the intended behaviour. It was read but not used as evidence beyond that.
- No files in the repository were changed.
