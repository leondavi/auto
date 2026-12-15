# Findings

**Summary:** The bug is in `lib/rank.sh`. `sort` splits fields on blanks, not only on tabs, so multi-word names shift the points field. Points totals are correct (load/merge are fine). I did not edit or run any fix.

## Observations
1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - There is no `-t` option, so sort's default field separator is the blank-to-nonblank transition (spaces and tabs both split fields).
   - For "Ana Lima<TAB>105", field 2 is "Lima" (or "Lima<TAB>105" depending on the sort), not 105. Single-word names (Bo, Dee, Eli) have the points as field 2.
   - Result: multi-word names (Ana Lima, Carla de Souza, Femi Okafor) are sorted on the wrong text.
2. `sh repro.sh` output (totals are right, order is wrong):
   ```
   1. Bo 69 / 2. Dee 69 / 3. Eli 38 / 4. Ana Lima 105 / 5. Carla de Souza 57 / 6. Femi Okafor 31
   ```
   - I checked these by hand against `results/*.txt`. Ana = 40+35+30 = 105, Bo = 25+30+14 = 69, Dee = 31+18+20 = 69, Eli = 8+27+3 = 38, Carla = 12+45 = 57, Femi = 22+9 = 31. They all match, so load.sh and merge.sh are producing correct sums.
3. `lib/merge.sh:6`: `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   - It emits tab-separated "name<TAB>points", in arbitrary awk order. That is fine, because rank.sh is meant to sort it.
4. `lib/load.sh:6` is the sed that turns "Name: points" into "name<TAB>points". It handles names with spaces correctly (not a cause).

## Hypotheses
- The fix is to make sort use tab as the separator: `sort -t "$(printf '\t')" -k2,2nr -k1,1`. POSIX sh has no `$'\t'`, and load.sh uses the same `printf '\t'` idiom.
- To test: run `sh repro.sh`. The expected order is Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. Bo comes before Dee because of the alphabetical tie-break.
- I did not run the fixed sort, so the exact fixed output is unverified.

## Open questions
- I did not read `lib/format.sh` (see Not examined), so I can't confirm it keeps the order and handles names with spaces.
- The README says nothing I checked about ranking rules (such as tie numbering). The "ties keep alphabetical order" comment in rank.sh implies Bo then Dee.

## Where to look first
- `lib/rank.sh:3`: the only change needed, as far as I can tell.
- After the fix, check `lib/format.sh` for the layout and numbering.

## Not examined
- `lib/format.sh` and `README.md`: I did not open them, because the evidence points to rank.sh. format.sh only displays the ranked lines.
- Locale/`sort` differences across platforms: I only ran on macOS.
