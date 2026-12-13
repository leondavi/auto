# Findings

## Summary

The sort that orders the leaderboard is in `lib/order.sh:6`, not `lib/rank.sh`. It uses `sort -k 2,2nr -k 1,1` with no `-t`, so it splits fields on blanks. The tab that separates name and points counts as a blank, so for multi-word names the sort key is the second word (e.g. ` Lima`), not the points. Those players get numeric key 0 and sink below the one-word names. The totals from `merge` are correct. The fix belongs in `lib/order.sh:6`. I did not change any file.

## Observations

Current output of `sh repro.sh` (verified by running it):

```
 1. Bo                        73
 2. Dee                       69
 3. Eli                       38
 4. Ana Lima                 105
 5. Carla de Souza            57
 6. Femi Okafor               47
```

1. **Sort key ignores the tab delimiter (main bug).** `lib/order.sh:6`:
   `  sort -k 2,2nr -k 1,1`
   `lib/rank.sh:3` is now only `exec sh "$(dirname "$0")/order.sh"`, so `rank.sh` itself has no sort. The stage that receives `name<TAB>points` lines is `lib/order.sh`.
   For `Ana Lima<TAB>105`, default sort fields are `Ana`, ` Lima`, `105`. Field 2 is ` Lima`, which numerically is 0. For `Bo<TAB>73` field 2 is `73`, which sorts correctly. This explains the output exactly: one-word names (Bo 73, Dee 69, Eli 38) sort by points; the multi-word names (Ana Lima, Carla de Souza, Femi Okafor) all get key 0 and fall to the bottom, ordered alphabetically among themselves after Eli.

2. **Upstream stages are correct for names and totals.**
   - `lib/load.sh:6`: `s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/` keeps internal spaces and emits a tab before the points.
   - `lib/merge.sh:3-6`: `awk -F'\t'`, `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`, then `printf "%s\t%d\n", p, pts[p]`. Output is unordered, which is fine because ordering happens later.
   - `lib/format.sh:3`: `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`. It only numbers lines in the order received; it is not the cause.

3. **Totals per player (from `results/*.txt`, which now includes `bridge.txt`):**
   - Ana Lima: chess 40 + go 35 + shogi 30 = 105
   - Bo: chess 25 + go 30 + shogi 14 + bridge 4 = 73
   - Dee: chess 31 + go 18 + shogi 20 = 69
   - Eli: chess 8 + go 27 + shogi 3 = 38
   - Carla de Souza: chess 12 + shogi 45 = 57
   - Femi Okafor: chess 22 + go 9 + bridge 16 = 47

   These match the repro's point column exactly, so merge/load are fine.

4. **Expected correct order:** Ana Lima 105, Bo 73, Dee 69, Carla de Souza 57, Femi Okafor 47, Eli 38. No ties.

5. **Tie-break `-k 1,1` also splits on blanks** (same cause), so `Ana Lima` is compared on `Ana`. Harmless here (no ties in the current data), but a tab-aware key fixes it too.

6. **Stale `findings.md` was present before this run** and described an older state (it cited `lib/rank.sh:3` as the sort and quoted totals Bo 69 / Femi 31 that no longer match the data). It has been replaced by this file.

## Hypotheses

- **H1 (strongly supported, not yet executed):** changing `lib/order.sh:6` to a tab-delimited sort fixes the order:
  `sort -t "$(printf '\t')" -k 2,2nr -k 1,1`
  Expected output: Ana Lima 105, Bo 73, Dee 69, Carla de Souza 57, Femi Okafor 47, Eli 38.
  Test: `sh repro.sh` after the edit. Also check with `sh repro.sh` that the numbering and widths are unchanged.
- The `-t` must be a real tab character. Use `"$(printf '\t')"` as `load.sh` does (`tab=$(printf '\t')`), or the shell-quoted literal `$'\t'` is not POSIX `sh`, so avoid it.

## Open questions

- I could not run the candidate sort fix: piping into `sh lib/order.sh` is a compound command and was refused, and `sort` is not in the allowed command list. The H1 fix is verified only by reading the code and by the arithmetic above.
- Whether the `-t` form behaves identically on macOS BSD `sort` as on GNU sort. POSIX requires `-t` to accept any single character, including tab, so it should; confirm with the repro.
- Why the regression appeared: commit `689a25f` ("Move ordering into lib/order.sh; add bridge results") moved the sort. The previous `rank.sh` may have had `-t`, which would make this a regression from that commit. I did not run `git log` / `git show` (not in the allowed command list), so this is unconfirmed.

## Where to look first

- `lib/order.sh:6` — the `sort` command missing `-t <tab>`. This is the bug.
- `lib/rank.sh:3` — only an `exec` wrapper; do not fix here.
- `lib/load.sh:6` — confirms names keep internal spaces and are tab-separated (the fix depends on this).
- `repro.sh` and `bin/leaderboard.sh:8-12` — pipeline order: load -> merge -> rank (order) -> format.
- `git show 689a25f -- lib/` — to see whether the earlier sort had `-t` (not run here).

## Not examined

- Git history: not inspected (no `git` commands allowed). Only `.git/COMMIT_EDITMSG` and the HEAD commit message were seen indirectly.
- `README.md` was read; it says the board is sorted "from most to fewest points" and does not define tie order, so the `-k 1,1` tie rule (alphabetical) is the existing behaviour and is kept by H1.
- No file in the repository was modified.
