# Findings

## Summary
The point totals are correct; the ordering is wrong. The sort in the ordering stage uses the default whitespace field splitting, so any player name containing a space (Ana Lima, Carla de Souza, Femi Okafor) has its "points" sort key taken from the second word of the name (0 when non-numeric). Those players sink, and the printed order is then alphabetical-by-first-word among the zeros. The fix belongs in the sort invocation in `lib/order.sh` (and/or `lib/rank.sh`, which delegates to it), not in merge or load.

## Observations (most important first)

1. **Ordering stage uses whitespace-separated fields, not tab-separated.** `lib/order.sh:6`:
   `  sort -k 2,2nr -k 1,1`
   There is no `-t` option. The input is `name<TAB>points` (produced by `lib/merge.sh:6`, `printf "%s\t%d\n"`), but `sort` splits on blanks, so for "Ana Lima<TAB>105" field 2 is `Lima`, not `105`.

2. **The output matches this exactly.** `sh repro.sh` printed:
   ```
    1. Bo                        73
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               47
   ```
   Single-word names (Bo 73, Dee 69, Eli 38) sort correctly by numeric field 2. Multi-word names get key 0 (`Lima`, `de`, `Okafor` are non-numeric) and fall to the bottom, ordered by field 1 (`Ana` < `Carla` < `Femi`). That is the symptom reported.

3. **Totals are correct.** I summed the per-game files by hand:
   - Ana Lima: go 35 + chess 40 + shogi 30 = 105
   - Bo: bridge 4 + chess 25 + go 30 + shogi 14 = 73
   - Dee: chess 31 + go 18 + shogi 20 = 69
   - Eli: chess 8 + go 27 + shogi 3 = 38
   - Carla de Souza: chess 12 + shogi 45 = 57
   - Femi Okafor: bridge 16 + chess 22 + go 9 = 47
   So `lib/merge.sh` and `lib/load.sh` produce the right numbers. Do not change them for this bug.

4. **The bug predates the last commit.** `git show 07e280d -- lib/rank.sh` shows the old line was `sort -k2,2nr -k1,1` in `lib/rank.sh`. The refactor copied the same key spec into `lib/order.sh` unchanged. So the commit moved the bug around but did not introduce the field-splitting issue. Bridge results (`results/bridge.txt`, added in the same commit) introduced Bo and Femi Okafor rows; Femi Okafor is one of the affected multi-word names.

5. **Pipeline wiring.** `bin/leaderboard.sh:8-12` runs `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`. `lib/rank.sh:3` is `exec sh "$(dirname "$0")/order.sh"`, so the sort really runs from `lib/order.sh`. `lib/format.sh:3` uses `NR` and `printf "%2d. %-22s %5d"`, so it prints in input order and does not re-sort. Ordering is entirely upstream of formatting.

6. **Parsing is fine for these names.** `lib/load.sh:6` keeps multi-word names intact (`\(.*[^[:space:]]\)` before the colon), and the output shows full names with the tab delimiter working, so the tab is present for `sort` to use if told to.

## Hypotheses
- **H1 (strong, consistent with all output):** `sort` without `-t` splits on blanks. Fix: use a tab separator for both keys, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `sort -t $'\t'` if the shell supports it; `sh` is POSIX, so use `printf`). Keep the tie-break by name on field 1.
  - Test: `printf 'Ana Lima\t105\nBo\t73\n' | sort -k 2,2nr -k 1,1` should show the bug (Bo first); add `-t` with a literal tab and Ana should come first. Run it through the real script once fixed: `sh repro.sh` should print Ana Lima 105 first, then Bo 73, Dee 69, Carla de Souza 57, Femi Okafor 47, Eli 38.
  - Note: a plain `sort -t,` or a space-only separator would be wrong, because names contain spaces; the separator must be the tab.
- **H2 (less likely):** locale-dependent collation could affect the name tie-break, but it does not explain the 105 sinking, so it is not the primary cause.

## Open questions
- Whether `sort -t` with a literal tab works identically on the macOS `sort` in this environment (it should; verify by running the fixed pipeline).
- Whether any other script or doc relies on the `rank.sh` output shape. Not checked; nothing else in the repo calls it beyond `bin/leaderboard.sh`.
- Expected tie-break behaviour for equal points is not specified in the README; the code comment says "ties by name". I kept that.

## Where to look first
1. `lib/order.sh:6` — the actual `sort` invocation with the wrong key spec. This is the fix location.
2. `lib/rank.sh:3` — thin wrapper that execs `order.sh`; no change needed unless the layout is to be simplified.
3. `lib/merge.sh:6` — confirms the tab-separated format `order.sh` receives; do not change the format, it's what the sort should key on.
4. `results/bridge.txt` — newly added, contains the multi-word name Femi Okafor; useful as an extra regression case.

## Not examined
- `lib/format.sh` beyond its printf/NR logic: read in full, it's short, no issue there.
- `git` history before `07e280d`: only the last commit was diffed, which was sufficient to show the key spec predates it.
- I did not run the pipeline stages individually (piping into `lib/*.sh` is not in the allowed command list), so H1 is verified by reasoning and by matching the output pattern, not by a direct sort experiment. A one-line `sort` test with a tab separator would settle it.
- No files in the repository were modified.
