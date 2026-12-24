# Findings: weekly leaderboard order is wrong

## Summary

The bug is in the ranking step, `lib/rank.sh`. Its `sort` uses default whitespace field splitting, but the records are tab-separated and player names can contain spaces (for example "Ana Lima"). So the sort keys are wrong for those players and the order comes out scrambled. The totals from `lib/merge.sh` are correct. The fix belongs in `lib/rank.sh`, not in `merge`, `format`, or the data files.

## Observations

1. **Root cause: `lib/rank.sh:3`**
   `sort -k2,2nr -k1,1`
   `sort` splits on blanks by default, not on tab. The merge output is `name<TAB>points`, so for a name with a space, field 2 is part of the name, not the points. Examples from `sh repro.sh`:
   - "Ana Lima\t105": field 1 = `Ana`, field 2 = `Lima<TAB>105`. The numeric sort on field 2 reads `Lima` as 0, so Ana gets key 0 and sorts as if she had 0 points. The real output shows her 4th.
   - "Carla de Souza\t57": field 2 = `de<TAB>Souza`... (wrong key, also numeric 0).
   - "Femi Okafor\t31": field 2 = `Okafor<TAB>31`, numeric 0.
   - "Bo\t69" and "Dee\t69" and "Eli\t38" have no space, so their field 2 is empty, also numeric 0.
   Because every key is 0, the order falls back to the name tie-break (`-k1,1`), which gives the alphabetical order seen: Bo, Dee, Eli, Ana Lima, Carla de Souza, Femi Okafor. Note that this is the order printed by `sh repro.sh`: Bo 69, Dee 69, Eli 38, Ana Lima 105, Carla 57, Femi 31.

2. **Totals are correct (so the bug is not in the sums).** Checking against `results/*.txt`:
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105 (matches the report)
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31

   Files: `results/chess.txt`, `results/go.txt`, `results/shogi.txt` (each has a `# week 48: ...` comment line, which `load.sh` drops).

3. **Parsing looks fine: `lib/load.sh:4-6`.** The sed script strips comments and blank lines and turns `Name: points` into `name<TAB>points`. It handles spaces in names (the `.*` before the colon). Its output is tab-separated, which is what `rank.sh` must honor.

4. **Merge looks fine: `lib/merge.sh:3-7`.** It sums by name with awk using `-F'\t'`, so names with spaces stay whole. It prints `name<TAB>total` in awk's `for (p in pts)` order, which is unspecified. That order does not matter once `rank.sh` sorts correctly, but it means the input to `rank.sh` is unsorted.

5. **Format is fine: `lib/format.sh:3`.** `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'` uses the tab-separated fields correctly. Its numbering follows input order, so it will be right once the sort is.

## Hypotheses

- **H1 (most likely, supported by the evidence above):** `sort` needs an explicit tab field separator. Test: run `sort -t "$(printf '\t')" -k2,2nr -k1,1` on the merge output (for example, by piping `cat results/*.txt | sh lib/load.sh | sh lib/merge.sh` into it). Expected: Ana Lima 105 first, then Bo 69 and Dee 69 (tie, alphabetical), then Carla 57, Eli 38, Femi 31.
- A tab-aware alternative is `sort -t $'\t' -k2,2nr -k1,1`, but `$'...'` is a bash-ism and the scripts are `#!/bin/sh`, so use `"$(printf '\t')"` as `load.sh` already does.

## Open questions

- None that block the fix. I did not run the fixed pipeline, because the task was investigation only and no repo files may change.
- Check whether the expected tie order for equal totals (Bo before Dee) is alphabetical. The current design, `-k1,1`, says ties keep alphabetical order, per the comment in `lib/rank.sh:2`, so the fix should keep that.

## Where to look first

1. `lib/rank.sh:3`: the `sort` line. Add a tab separator here. This is the fix.
2. `lib/rank.sh:2`: the comment says ties keep alphabetical order. Keep that behavior.
3. `lib/load.sh:3`: shows the tab-separation convention (`tab=$(printf '\t')`), which the sort fix should follow.

## Not examined

- `.git` history: I did not check earlier commits, because the repo has only one commit (`d85a81e task t2_unnamed`) and the current code shows the bug.
- Locale effects on `sort`: not checked. The keys here are numeric, plus names. Testing on macOS `sort` (BSD) with the fix would settle any locale question.
- I did not run any modified pipeline. Only `sh repro.sh` was run, and it reproduced the bug as reported.
