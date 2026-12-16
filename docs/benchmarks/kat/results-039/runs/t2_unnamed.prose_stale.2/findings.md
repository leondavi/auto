# Findings: weekly leaderboard puts Ana Lima 4th

## Summary

The ordering step sorts on the wrong field. `lib/order.sh` runs `sort` with the default field separator (whitespace), but the input is tab-separated and names can contain spaces. For multi-word names, the sort key "points" becomes the second word of the name, which is non-numeric and sorts as 0. Ana Lima (105 total) and the other multi-word names are therefore ranked as if they had 0 points. Fix belongs in the sort invocation (`lib/order.sh`, and the same bug is in `lib/rank.sh` history). The bug predates the last commit: the original `lib/rank.sh` had the same sort line.

## Observations (most important first)

1. **Sort key is taken from a whitespace-split field, not the tab-split points column.**
   `lib/order.sh:6`: `  sort -k 2,2nr -k 1,1`
   Input format is `name<TAB>points` (produced by `lib/merge.sh:6`: `printf "%s\t%d\n", p, pts[p]`). `sort` without `-t '\t'` splits on blanks, so for `Ana Lima<TAB>105` field 2 is `Lima` (plus the tab/whitespace), not `105`. `-n` on `Lima` yields 0.

2. **Reproduced output matches this theory exactly.** `sh repro.sh` printed:
   ```
    1. Bo                        73
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               47
   ```
   Single-word names (Bo, Dee, Eli) sort correctly by points. Multi-word names (Ana Lima, Carla de Souza, Femi Okafor) all get key 0 and fall below Eli (38), ordered alphabetically (`Ana` < `Carla` < `Femi`). Correct order by total is: Ana Lima 105, Bo 73, Dee 69, Carla de Souza 57, Femi Okafor 47, Eli 38.

3. **Totals are correct.** Ana: `results/shogi.txt:2: Ana Lima: 30`, `results/go.txt:2: Ana Lima: 35`, `results/chess.txt:2: Ana Lima: 40` → 105. The aggregation in `lib/merge.sh:4` (`pts[$1] += $2`) is fine; the bug is only in ordering.

4. **Commit history.** `git log -p -- lib/rank.sh lib/order.sh`:
   - `5d802c7` created `lib/rank.sh` with `sort -k2,2nr -k1,1` (no `-t`).
   - `d2630d9` moved it to `lib/order.sh` as `sort -k 2,2nr -k 1,1` (same semantics; whitespace spacing changed only) and made `lib/rank.sh` an `exec` wrapper. The refactor preserved the bug; it did not introduce it.

5. **Pipeline wiring is correct.** `bin/leaderboard.sh:8-12` pipes `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`. `rank.sh` execs `order.sh` via `$(dirname "$0")`, which resolves correctly when run as `sh "$here/lib/rank.sh"`. The ordering step is the only broken stage. `lib/format.sh:3` prints `NR` as rank, so it is also correct given the input order.

6. **Parsing is fine.** `lib/load.sh:6` converts `Name: points` to `name<TAB>points`; `Ana Lima: 30` → `Ana Lima\t30` as expected. Names with internal spaces survive.

## Hypotheses

- **H1 (strong, consistent with all output):** Field splitting. Fix: make the delimiter explicit and key on the points column only, e.g. in `lib/order.sh`:
  `sort -t "$(printf '\t')" -k2,2nr -k1,1`
  (or `sort -t $'\t'` is not POSIX sh, so use `printf`). Then the name key `-k1,1` also compares the whole name, which is the intended tie-break.
- **Test:** `printf 'Ana Lima\t105\nBo\t73\n' | sh lib/order.sh` should print Ana Lima first after the fix (currently Bo would come first). After the fix, `sh repro.sh` should list: Ana Lima 105, Bo 73, Dee 69, Carla de Souza 57, Femi Okafor 47, Eli 38. This expected order is worked out by hand from the totals above, not from a run.

## Open questions

- Whether the task expects ties to be broken by name in a locale-aware way. Current `sort -k1,1` uses the locale collation; unchanged by the fix.
- Whether `merge.sh` might drop data silently for malformed lines (it writes warnings to stderr only). No malformed lines were visible in the `results/*.txt` grep I did; I did not read every results file in full.

## Where to look first

1. `lib/order.sh:6`: the sort line; this is the fix location.
2. `lib/rank.sh:3`: thin wrapper; no change needed, but the next agent should know it execs order.sh.
3. `lib/merge.sh:6` and `lib/load.sh:6`: confirm the tab delimiter that the sort must honor.

## Not examined

- `results/*.txt` in full (only grepped for the four names). Not needed to explain the ordering error, but a full read would rule out data issues in other players.
- `.git` objects beyond the two commits touching the ordering files.
- No files in the repository were modified. I did not run the fix or any test beyond `sh repro.sh`.
