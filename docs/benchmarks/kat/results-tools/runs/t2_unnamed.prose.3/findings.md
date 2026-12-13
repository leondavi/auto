# Findings

## Summary

The totals are correct; the ordering is wrong. `lib/rank.sh` sorts on whitespace-separated fields, but the records are tab-separated and names contain spaces. For any name with a space (Ana Lima, Carla de Souza, Femi Okafor), the numeric sort key is a word from the name, not the points, so those players sort as if they had 0 points. Fix belongs in `lib/rank.sh` (field separator), not in the other stages.

## Observations

1. **Ordering bug (most important)** — `lib/rank.sh:3`:
   `sort -k2,2nr -k1,1`
   No `-t` is given, so sort splits fields on blanks (spaces and tabs). `merge.sh` emits `name<TAB>points`, so for "Ana Lima\t105" the fields are `Ana`, `Lima`, `105`. Key 2 is `Lima`, which sorts numerically as 0. Same for "Carla de Souza\t57" (key 2 = `de`) and "Femi Okafor\t31" (key 2 = `Okafor`). Single-word names ("Bo", "Dee", "Eli") split correctly.

2. **Totals are correct** — `lib/merge.sh:4`:
   `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`
   Hand-check against `results/*.txt`:
   - Ana Lima: 40 + 35 + 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Eli: 8 + 27 + 3 = 38
   - Carla de Souza: 12 + 45 = 57
   - Femi Okafor: 22 + 9 = 31

   The output of `sh repro.sh` matches these totals. The bug is only in the order.

3. **Observed output** (from `sh repro.sh`):
   ```
    1. Bo                        69
    2. Dee                       69
    3. Eli                       38
    4. Ana Lima                 105
    5. Carla de Souza            57
    6. Femi Okafor               31
   ```
   Bo, Dee, Eli are ordered by their real totals. The three multi-word names all fall after Eli, in alphabetical order (Ana, Carla, Femi), which is what a zero key produces. This matches hypothesis 1 exactly.

4. **Input format** — `lib/load.sh:6`: the `s/…/\1$tab\2/` substitution turns `Name: points` into `name<TAB>points`. Tab is the separator the rest of the pipeline uses (`lib/merge.sh:3` uses `-F'\t'`), so `rank.sh` is the stage that does not match it.

5. **Format stage is fine** — `lib/format.sh:3` uses `-F'\t'` and prints `NR`, so the rank numbers follow sort order. No change needed there.

## Hypotheses

- **H1 (strong):** Adding a tab field separator to the sort fixes the order. Proposed change at `lib/rank.sh:3`:
  `sort -t "$(printf '\t')" -k2,2nr -k1,1`
  (`lib/load.sh` already uses `tab=$(printf '\t')`, so the same idiom fits the codebase.) With `-t`, key 1 becomes the full name, so the alphabetical tie-break compares whole names.
  Test: `sh repro.sh` after the change should print the order below.

  **Expected correct order** (most points first, ties alphabetical):
  1. Ana Lima 105
  2. Bo 69
  3. Dee 69
  4. Carla de Souza 57
  5. Eli 38
  6. Femi Okafor 31

  Test by comparing the output with this list.

## Open questions

- None that block the fix. I did not run the sort change, because I was asked not to modify the repository, and only read-only commands were available for testing. The sort behavior above is from reading the code and the field-splitting rules of `sort`, not from running a modified version. The next agent should confirm with `sh repro.sh` after the change.
- Whether `results/` is expected to contain more game files than `chess`, `go`, `shogi` (`bin/leaderboard.sh:8` reads `"$dir"/*.txt`). Not relevant to this bug.

## Where to look first

1. `lib/rank.sh:3` — the sort has no tab separator. This is the cause.
2. `lib/load.sh:6` — confirms that the pipeline's data format is tab-separated.
3. `lib/merge.sh:4` — confirms the totals are right, so the fix should not touch the merge logic.

## Not examined

- `.git` history: I did not check whether `rank.sh` changed recently; the latest commit is `ce21c36 task t2_unnamed`, and the bug is explained by the code alone.
- `results/` file contents beyond the three games: only `chess.txt`, `go.txt`, `shogi.txt` exist, and I read all three.
- Tie-break behavior for names that share a first word after the fix: none of the current players share one, so this is untested.
