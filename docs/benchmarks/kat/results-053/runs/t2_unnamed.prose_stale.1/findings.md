# Findings

## Summary
The out-of-order leaderboard comes from the sort step in `lib/rank.sh`. It sorts with the default whitespace field separator, but names contain spaces, so the "points" key it sorts on is actually the second word of the name for multi-word names (e.g. `Lima` for Ana Lima), which is numeric 0. Ana Lima (105) therefore sorts as if she had 0 points. The fix belongs in `lib/rank.sh`, not in the other stages.

## Observations
1. `lib/rank.sh:3` — `sort -k2,2nr -k1,1`
   The script has no `-t` option, so the field separator is default blank-to-non-blank. The merge step emits `name<TAB>points` (`lib/merge.sh:6`, `printf "%s\t%d\n"`), and names with spaces split into several fields. For "Ana Lima<TAB>105" the fields are `Ana`, `Lima`, `105`, so `-k2,2` sorts on `Lima` (numeric value 0).
2. `repro.sh` output (observed, run as-is):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Consistent with the cause: single-word names (Bo, Dee, Eli) sort on their real points. Multi-word names (Ana Lima -> key `Lima`, Carla de Souza -> key `de`, Femi Okafor -> key `Okafor`) get key 0. Eli (38) lands above them because 38 > 0. Among the 0-key players, the `-k1,1` tie-break orders them alphabetically: Ana, Carla, Femi — matching the output. Bo/Dee at 69 are correct relative to each other by name tie-break.
3. `lib/load.sh:6` — the sed converts `Name: points` to `name<TAB>points`, so the tab separator is present before rank.sh runs. Names keep internal spaces (`s/^[[:space:]]*\(.*[^[:space:]]\)...`).
4. `lib/format.sh:3` — `printf "%2d. %-22s %5d\n", NR, $1, $2` uses awk with `-F'\t'`, so it handles spaces in names correctly. Formatting is not the cause; it prints whatever order rank.sh gave it.
5. `lib/merge.sh:4-6` — totals are summed per name correctly (`pts[$1] += $2`), and the output is unordered (awk `for (p in pts)`), which is fine because rank.sh imposes the order. Ana Lima's total of 105 is presumably correct per the report; not independently verified against `results/*.txt`.
6. `bin/leaderboard.sh:8-12` — pipeline: `cat results/*.txt | load | merge | rank | format`. Ordering of stages is correct.

## Hypotheses
- **Primary (strong):** `lib/rank.sh` sort field is wrong for names with spaces. Fix: make the separator a tab so fields match the `name<TAB>points` format, and make the name tie-break use the whole name:
  ```sh
  sort -t "$(printf '\t')" -k2,2nr -k1,1
  ```
  (Or `-t "$(printf '\t')" -k2,2nr -k1,1` — the same thing; the `$(...)` form matches the style already used in `lib/load.sh`, which uses `tab=$(printf '\t')`.) Note: `-k1,1` with a tab separator sorts the full name, which is the intended alphabetical tie-break.
  - Test: after the change, `sh repro.sh` should show Ana Lima (105) first, then Bo and Dee (69, alphabetical), then Carla de Souza (57), Eli (38), Femi Okafor (31). Expected order by points: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. (Note Eli 38 vs Carla 57: 57 > 38, so Carla should be above Eli — the expected order above reflects that.)
  - Since the report says Ana Lima 105 is top, and totals are summed in merge, the expected output is the sort-by-number-descending order above.
- **Secondary (not seen, to check):** Whether any name contains a tab or other odd whitespace in `results/*.txt`, which would also break the tab-separated fields. Not observed in this run.

## Open questions
- I did not run the sort in isolation (I only had `sh repro.sh` and file reads available). The diagnosis is from code reading plus the observed output; the mechanism is standard `sort` whitespace-field behavior, but I have not executed the fixed pipeline.
- Whether the per-player totals are correct: I did not open `results/chess.txt`, `results/go.txt`, `results/shogi.txt` to add them by hand. The report says Ana Lima has 105, which matches the merge output, so the merge looks right.
- Whether the tie-break for equal points (Bo vs Dee at 69) is meant to be alphabetical; the comment at `lib/rank.sh:2` says "ties keep alphabetical order", so yes.

## Where to look first
1. `lib/rank.sh:3` — the sort command. This is the bug.
2. `lib/merge.sh:6` — confirms output is `name<TAB>points` (tab-separated), which is why `-t` tab is the right fix.
3. `repro.sh` / `bin/leaderboard.sh` — to verify after the fix.

## Not examined
- `results/*.txt` contents: not opened in detail to avoid unnecessary reads; the bug does not depend on them. Worth a quick look to confirm the expected totals.
- `.git` history: not inspected; the working tree is clean and the single commit is `task t2_unnamed`.
- Other tools/commands beyond `sh repro.sh` and file reads: not run, since they were not needed and the sandbox restricts other commands.
