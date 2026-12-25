# Findings: weekly leaderboard out of order

## Summary

The totals are correct; the ordering is wrong. The sort step in `lib/rank.sh` uses `sort`'s default whitespace field splitting, so for names containing a space (Ana Lima, Carla de Souza, Femi Okafor) the sort key `-k2` is a word of the name, not the points. Those players sort as 0 points. The fix belongs in `lib/rank.sh`, not in `lib/merge.sh` or `lib/load.sh`.

## Observations

1. **Sort step (root cause candidate)**: `lib/rank.sh:3`
   ```
   sort -k2,2nr -k1,1
   ```
   The input is tab-separated (`name<TAB>points`, produced by `lib/merge.sh:6`), but `sort` is not given `-t`, so it splits on blanks. For `Ana Lima<TAB>105` the fields are `Ana`, `Lima`, `105`; `-k2,2` selects `Lima`, which is non-numeric and counts as 0 under `-n`. For single-word names like `Bo<TAB>69`, field 2 is `69`, which is correct. This explains the reported output exactly (see below).

2. **Repro output** (`sh repro.sh`, current state):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Single-word players (Bo, Dee, Eli) are sorted by their real points. Multi-word players are all treated as 0 and fall into the alphabetical tie-break (`-k1,1`): Ana Lima, Carla de Souza, Femi Okafor, which is the order they appear in. Correct order by points would be Ana Lima 105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31.

3. **Totals are correct** (hand-checked against `results/*.txt`):
   - `results/chess.txt:2` `Ana Lima: 40`, `results/go.txt:2` `Ana Lima: 35`, `results/shogi.txt:2` `Ana Lima: 30` → 105 ✓
   - Bo: 25 + 30 + 14 = 69 ✓ (`results/chess.txt:3`, `results/go.txt:3`, `results/shogi.txt:3`)
   - Dee: 31 + 18 + 20 = 69 ✓ (`results/chess.txt:5`, `results/go.txt:4`, `results/shogi.txt:5`)
   - Eli: 8 + 27 + 3 = 38 ✓ (`results/chess.txt:6`, `results/go.txt:5`, `results/shogi.txt:6`)
   - Carla de Souza: 12 + 45 = 57 ✓ (`results/chess.txt:4`, `results/shogi.txt:4`)
   - Femi Okafor: 22 + 9 = 31 ✓ (`results/chess.txt:7`, `results/go.txt:6`)

   So `lib/load.sh` and `lib/merge.sh` produce correct data. Merge's `awk` output order is unspecified (`for (p in pts)`), but that is harmless because `rank.sh` re-sorts everything.

4. **Parsing is fine**: `lib/load.sh:6` strips the `Name: points` form to `name<TAB>points` and keeps spaces inside names (the printed names are intact), so the bug is not in parsing.

5. **Formatting is fine**: `lib/format.sh:3` `printf "%2d. %-22s %5d\n", NR, $1, $2` uses `NR` for rank and prints the names correctly; it trusts the order from `rank.sh`.

## Hypotheses

- **H1 (main, strongly supported by the output pattern, not run in isolation)**: Adding `-t` with a literal tab to the sort fixes it:
  `sort -t "$(printf '\t')" -k2,2nr -k1,1`
  Expected result: Ana Lima 105, Bo 69, Dee 69, Eli 38, Carla de Souza 57... i.e. Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.
  Test: `sh repro.sh` after the change. Ties Bo/Dee should stay alphabetical (Bo before Dee).
- Caveat for the fixer: `-k1,1` with `-t` tab compares the whole name, which is what we want. Don't use `-k1,1` without `-t` on names with spaces, or the tie-break will also split on spaces (this does not change order here, but is fragile).
- I could not run the isolated pipe to confirm H1 because the sandbox refuses piped commands for this run; the pattern in observation 2 is consistent with the blank-splitting explanation for all six rows.

## Open questions

- Whether the intended tie-break for equal points is alphabetical (current behaviour, `-k1,1`) or something else. The README says nothing about ties; the code comment at `lib/rank.sh:2` says "ties keep alphabetical order", so keep that.
- Whether any results file may contain tabs or a different separator. None of the three files do (checked by reading them).

## Where to look first

1. `lib/rank.sh:3` — the sort command; the fix goes here.
2. `repro.sh` and `bin/leaderboard.sh:8-12` — pipeline order (load → merge → rank → format); confirms rank runs on merged `name<TAB>points` lines.
3. `lib/merge.sh:6` — confirms the tab separator that `sort` must use.

## Not examined

- `.git` history: not inspected. The working tree was clean at start and the single commit is `task t2_unnamed`; history was not needed to locate the bug.
- Locale effects on `sort` (e.g. case or accent ordering of tie-break names): not examined; not related to the reported symptom.
- `results/` contents beyond the three `.txt` files: none exist.
- No files in the repository were modified; only `findings.md` was created.
