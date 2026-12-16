# Findings: weekly leaderboard order is wrong

## Summary
The totals are correct; the ordering is wrong. The sort in `lib/order.sh` splits fields on whitespace instead of tab, so any name containing a space (Ana Lima, Carla de Souza, Femi Okafor) is sorted by a wrong "points" field and drops to the bottom group. The fix belongs in `lib/order.sh` (add a tab field separator to `sort`).

## Observations
Most important first.

1. `lib/order.sh:6` — `  sort -k 2,2nr -k 1,1`
   - `sort` uses default whitespace field splitting, but the input is tab-separated (`name<TAB>points`, produced by `lib/merge.sh:6` via `printf "%s\t%d\n"`). For "Ana Lima\t105", sort sees fields `Ana`, `Lima`, `105`. Key `-k 2,2nr` is therefore `Lima` → numeric value 0, not 105.
   - Result: Bo 73, Dee 69, Eli 38 sort correctly (single-word names); Ana Lima, Carla de Souza, Femi Okafor all get key 0 and fall into a tie-break by `-k 1,1` (first word: Ana, Carla, Femi), placing Ana 4th.
   - Current `sh repro.sh` output matches this exactly: Bo 73 (1st), Dee 69 (2nd), Eli 38 (3rd), Ana Lima 105 (4th), Carla de Souza 57 (5th), Femi Okafor 47 (6th).

2. `lib/merge.sh:6` — `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   - Emits the tab-separated pairs. Totals verified by hand against `results/` (see below), so this stage is correct.

3. `lib/format.sh:3` — `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`
   - Uses `-F'\t'` correctly; names are printed intact. Not the cause.

4. `bin/leaderboard.sh:8-12` — pipeline `cat "$dir"/*.txt | load | merge | rank | format`.
   - Sends the stages in the order described above.

5. `lib/rank.sh:3` — `exec sh "$(dirname "$0")/order.sh"`
   - Just delegates to `lib/order.sh`. The sort is only in `order.sh`; `rank.sh` is a passthrough.

6. Hand-check of totals (from `results/*.txt`, week 48):
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105 ✓
   - Bo: chess 25 + go 30 + shogi 14 + bridge 4 = 73 ✓
   - Dee: chess 31 + go 18 + shogi 20 = 69 ✓
   - Eli: chess 8 + go 27 + shogi 3 = 38 ✓
   - Carla de Souza: chess 12 + shogi 45 = 57 ✓
   - Femi Okafor: chess 22 + go 9 + bridge 16 = 47 ✓

   Sum-by-player is correct; only the ordering is broken.

## Hypotheses
- **H1 (strong, consistent with all evidence):** `sort` in `lib/order.sh:6` lacks `-t "$(printf '\t')"` (or `-t $'\t'`-equivalent). Multi-word names break the `-k 2,2` key. Test: in a shell, run the pipeline (`sh lib/load.sh`, etc.) and pipe the merge output into `sort -k 2,2nr -k 1,1` vs `sort -t "$(printf '\t')" -k 2,2nr -k 1,1`; the first gives Ana Lima at position 4 (or lower), the second gives 105 first. Fix: add the tab separator to the sort in `lib/order.sh`.
  - Caveat for the fix: the tie-break `-k 1,1` also needs the tab separator, otherwise the name key becomes just the first word. With `-t` set, `-k 1,1` is the whole name field, which is the intended tie-break.
- Expected correct order after the fix (from the hand-checked totals): Ana Lima 105, Bo 73, Dee 69, Carla de Souza 57, Femi Okafor 47, Eli 38. The next agent should confirm `sh repro.sh` matches this.

## Open questions
- Whether `lib/order.sh` was intentionally changed in commit `2bbd63b` ("Move ordering into lib/order.sh; add bridge results"). The previous ordering code (possibly in `lib/rank.sh` before the move) might have had the tab separator; comparing `git show 2bbd63b -- lib/` would confirm if the regression came from that commit. I did not run git (not in the allowed command list), so this is unverified.
- Whether `bridge.txt` is a regression trigger: it adds Bo and Femi lines and a `#` comment header. Those are handled correctly by `lib/load.sh:4` (comments and blank lines deleted), so it does not appear to cause the bug, but this was not tested in isolation.

## Where to look first
1. `lib/order.sh:6` — the `sort` call missing the tab field separator. This is the fix site.
2. `lib/rank.sh:3` — confirms the sort lives in `order.sh`; no change expected here.
3. `lib/merge.sh:6` — confirms the tab-separated output format that the sort must split on.
4. `results/*.txt` — the source data; totals above were checked by hand.

## Not examined
- Git history of `2bbd63b` and earlier commits (no `git` command was allowed in this run, so I did not diff the move of the sort into `lib/order.sh`).
- Actual execution of the pipeline stages individually (piped commands were not in the allowed list, so I could not isolate `lib/order.sh` with the merge output; the diagnosis is from reading the code and reproducing the output from `sh repro.sh`, which matches exactly).
- Other possible issues with names containing special characters or tabs (none seen in `results/`).
