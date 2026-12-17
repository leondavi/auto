# Findings

**Summary:** The totals are correct; the ordering is wrong. `lib/order.sh` sorts with plain whitespace-delimited sort keys, but the input is tab-separated and names can contain spaces. For multi-word names the sort key "field 2" is the second word of the name (e.g. `Lima`), not the points, so those players fall to the bottom of the numeric sort. Fix belongs in `lib/order.sh`.

## Observations

1. **Root cause, `lib/order.sh:6`:**
   `  sort -k 2,2nr -k 1,1`
   No `-t` tab delimiter is given, so sort splits on blanks. For `Ana Lima<TAB>105` the fields are `Ana`, `Lima`, `105`. Key 2 becomes `Lima`, which is non-numeric, so `nr` treats it as 0. Ana, Carla (`de`) and Femi (`Okafor`) all get 0 and are placed after Bo/Dee/Eli (who have no second word, so their key 2 is the points number).
   Reproduced: `repro.sh` output matches this exactly: Bo 73, Dee 69, Eli 38, then Ana Lima 105, Carla de Souza 57, Femi Okafor 47 (zeros, tie-broken by name).

2. **Pipeline wiring, `lib/rank.sh:3`:** `exec sh "$(dirname "$0")/order.sh"`. This just runs the sort; it is not itself buggy, but it is where ordering is invoked. `bin/leaderboard.sh:11` calls it between `merge.sh` and `format.sh`.

3. **Merge is correct, `lib/merge.sh:4`:** `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`. Hand-checked totals against `results/*.txt` all match the expected values: Ana 40+35+30=105, Bo 25+30+14+4=73, Dee 31+18+20=69, Eli 8+27+3=38, Carla 12+45=57, Femi 22+9+16=47. So the leaderboard numbers are right; only order is wrong.

4. **Parse is correct, `lib/load.sh:6`:** the sed converts `Name: points` to `name<TAB>points`, keeping spaces inside names. Good.

5. **Format, `lib/format.sh:3`:** `printf "%2d. %-22s %5d\n", NR, $1, $2` prints in input order, so it is not the cause.

## Hypotheses

- Fix: make the sort tab-delimited and numeric on the points column, e.g.
  `sort -t "$(printf '\t')" -k2,2nr -k1,1`
  (the tab must be a literal tab; `-t '\t'` is not a tab in POSIX sort). Expected result: Ana Lima 105, Bo 73, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 47 → actually Eli 38 < Femi 47, so order is Ana 105, Bo 73, Dee 69, Carla 57, Femi 47, Eli 38.
  Test: `sh repro.sh` should print Ana Lima first, then Bo, Dee, Carla de Souza, Femi Okafor, Eli.
  (The sentence "Expected result: ..." above lists the same order; Eli 38 is last, below Femi 47.)
- Expected correct ranking (from hand totals): 1 Ana Lima 105, 2 Bo 73, 3 Dee 69, 4 Carla de Souza 57, 5 Femi Okafor 47, 6 Eli 38.

## Open questions

- None material. I did not confirm the exact `sort` behaviour by running it in isolation (piped commands were not allowed), but the repro output matches the hypothesis exactly, so I am confident in it.

## Where to look first

- `lib/order.sh:6`: the sort command; this is the fix site.
- `lib/rank.sh:3`: only to confirm it execs `order.sh`.
- `results/*.txt`: to check the expected totals.

## Not examined

- `git show e3f706a` (last commit "Move ordering into lib/order.sh") to see what changed; I did not run git, since it is outside the allowed commands. It may show the sort was previously tab-aware and got lost in that move, which would be worth checking before editing.
- Ties: the tie-break `-k1,1` compares names with locale collation; I did not check for locale effects.
- No files in the repo were modified.
