# Findings

- **Summary:** The bug is in `lib/rank.sh`. `sort` splits fields on whitespace, not tabs, so any name containing a space breaks the numeric key. Load and merge are correct. The fix is a one-line change to the `sort` call. I did not apply it.

## Observations

1. `lib/rank.sh:3`: `sort -k2,2nr -k1,1`
   - There is no `-t`, so `sort` splits fields on blank-to-non-blank transitions. A line `Ana Lima<TAB>105` has field 1 = `Ana` and field 2 = `Lima<TAB>105`.
   - Field 2 is then compared numerically. It starts with `Lima`, so it parses as 0.
   - Names with a space ("Ana Lima", "Carla de Souza", "Femi Okafor") get key 0 and sort last or in odd places. Single-word names ("Bo", "Dee", "Eli") sort by their real points.
   - This matches the repro. Output is Bo 69, Dee 69, Eli 38, then Ana 105, Carla 57, Femi 31. The three single-word names come first, ordered correctly. The three multi-word names come after, and they are ordered by the tie-break key `-k1,1`, which is alphabetical.
   - The ordering of the multi-word names is therefore wrong too (105, 57, 31 only looks right by coincidence of alphabetical order).
2. `lib/merge.sh:4`: `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`
   - Sums are correct. I ran load and merge by hand and got Bo 69, Carla de Souza 57, Eli 38, Femi Okafor 31, Dee 69, Ana Lima 105 (tab-separated, in hash order). The totals are right.
3. `lib/load.sh:4-6`: converts `Name: points` to `name<TAB>points`. The output was verified with `cat -et` to be a single tab between name and points. It is not the cause.
4. `lib/format.sh:3`: `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. It uses `-F'\t'`, so it is fine. It only numbers lines in the order it receives them.
5. `bin/leaderboard.sh:8-12` is a plain pipeline: cat, load, merge, rank, format. It is fine.

## Hypotheses

- **Cause (high confidence):** the missing `-t` in `lib/rank.sh:3`. The proposed fix is to make `sort` use a literal tab as its separator, for example `sort -t "$(printf '\t')" -k2,2nr -k1,1`. Since this is POSIX `sh`, set `tab=$(printf '\t')` first, as `lib/load.sh:3` does.
- **How to test:** run `sh repro.sh`. The expected order is Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. Bo and Dee tie at 69, and the alphabetical tie-break puts Bo first.
- I could not run the proposed `sort -t` command myself. The tool refused a quoted command substitution, so the fix is unverified.

## Open questions

- None that affect the fix. I did not check whether ties should be case-insensitive or locale-aware, because the README only says "ties keep alphabetical order".

## Where to look first

- `lib/rank.sh:3`: this is the only line that needs to change.

## Not examined

- `.git` history. The bug is clear from the code and the repro.
- Edge cases such as non-numeric points, which `merge.sh` already reports on stderr. They are not relevant to this bug.
