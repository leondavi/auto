# Findings: weekly leaderboard order is wrong

## Summary

The totals are correct (Ana Lima = 105, confirmed). The bug is in the ranking stage: `lib/rank.sh` sorts with `sort`'s default whitespace field splitting, but the lines it receives are tab-separated with names that contain spaces. The sort key for field 2 therefore lands on the wrong token (for "Ana Lima" it is "Lima", which is non-numeric, so it sorts as 0). The fix belongs in `lib/rank.sh`, not in merge/load/format.

## Observations

1. **Root cause, `lib/rank.sh:3`**: `sort -k2,2nr -k1,1`
   - No `-t` separator is given, so `sort` splits fields on blanks. The input is `name<TAB>points`, so a name with a space splits into multiple fields.
   - `-k2,2nr` then compares the wrong token. Evidence from running the stages:
     - `Ana Lima<TAB>105` → key is `Lima`, numeric value 0, so she sorts after the numeric entries. She lands 4th.
     - `Carla de Souza<TAB>57` → key is `de`, value 0, so she sorts among the zeros (5th).
     - `Femi Okafor<TAB>31` → key is `Okafor`, value 0 (6th, but only by tie-break order).
     - Single-word names (`Bo`, `Dee`, `Eli`) sort correctly because their points are field 2.
   - Isolated check: feeding `lib/rank.sh` the tab-separated input directly reproduces the same wrong order (Bo, Dee, Eli, Ana Lima, Carla de Souza, Femi Okafor).

2. **Current output of `sh repro.sh`** (exit 0), observed:
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Expected order by the README spec (`README.md:8-9`, "prints them from most to fewest points"; ties alphabetical per `lib/rank.sh:2`): Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.

3. **Upstream stages are correct.** Output of `load | merge` (before ranking), with tabs shown as `	`:
   ```
   Bo	69
   Carla de Souza	57
   Eli	38
   Femi Okafor	31
   Dee	69
   Ana Lima	105
   ```
   Totals verified by hand against the raw `Name: points` lines (`grep -h ':' results/*.txt`): Ana 35+40+30=105, Bo 30+25+14=69, Dee 18+31+20=69, Eli 27+8+3=38, Carla 12+45=57, Femi 9+22=31. `lib/load.sh` strips `#` comments (`results/chess.txt` first line is `# week 48: chess`) and turns `Name: points` into `name<TAB>points`; `lib/merge.sh:4` sums with `pts[$1] += $2`. Nothing there is implicated.

4. **Pipeline wiring**, `bin/leaderboard.sh:8-12`: `cat "$dir"/*.txt | load | merge | rank | format`. Only `rank` is at fault; `format` (`lib/format.sh:3`, `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`) uses tab correctly and just prints what rank emits.

## Hypotheses

- **H1 (strong, shown by reproduction):** `lib/rank.sh:3` needs an explicit tab separator, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1` (the tab variable is the same idiom `lib/load.sh:3` uses). Test: pipe the merged output through the fixed rank and check `sh repro.sh` gives the expected order above.
- **H1 secondary:** the tie-break `-k1,1` has the same issue. With the tab separator it compares the whole name, which is what "ties keep alphabetical order" (`lib/rank.sh:2`) means. Without `-t`, `-k1,1` would only compare the first word (e.g. "Carla" vs "Carlos" would be compared by "Carla" alone). Fixing `-t` fixes both keys.
- **H2 (ruled out):** the merge stage is splitting names or double counting. Checked: merged output above has one line per player with correct sums.
- **H3 (not seen):** sort locale. Only matters for alphabetical ties; the repro data has Bo/Dee at 69, which resolves alphabetically either way. Not tested under other locales.

## Open questions

- Whether `sort` on the grader's machine uses a different locale that changes tie order for names with mixed case or accents. Not settled; the fix should be checked with the repro output and the expected ordering above.
- Whether any results file uses a delimiter other than tab after `load.sh`. `load.sh` always emits a tab (`lib/load.sh:5`), so this should not happen, but I did not test malformed or unusual input.

## Where to look first

1. `lib/rank.sh:3` — the sort command with no `-t`. This is the bug.
2. `lib/load.sh:3-6` — shows how the tab is produced (`tab=$(printf '\t')`) and the output format the sort must match.
3. `bin/leaderboard.sh:8-12` — confirms the stage order and that `rank` sits between merge and format.

## Not examined

- `results/go.txt` and `results/shogi.txt` line-by-line: they were included in the `cat results/*.txt` run and the totals are consistent, but I did not check each line for edge cases (e.g. extra spaces or odd punctuation) beyond what `load.sh` already handles.
- `sed` regex details in `lib/load.sh:4-6`: not changed by this bug; the output lines were correct.
- No files in the repo were modified. Only `findings.md` was created. Commands run were read-only (`cat`, `sh repro.sh`, `sh lib/*` piping).
