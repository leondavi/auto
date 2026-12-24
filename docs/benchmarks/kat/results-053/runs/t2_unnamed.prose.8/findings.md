# Findings: weekly leaderboard order is wrong

## Summary
The totals are computed correctly. The bug is in the sort step in `lib/rank.sh`: it splits fields on whitespace, but the records are tab-separated and names can contain spaces. Any name with a space ("Ana Lima", "Carla de Souza", "Femi Okafor") gets its sort key taken from the wrong field, so its points are read as 0. The fix belongs in `lib/rank.sh`.

## Observations

1. **Root cause, `lib/rank.sh:3`:**
   `sort -k2,2nr -k1,1`
   No `-t` is given, so sort uses the default field separator (blank-to-non-blank transitions). For `Ana Lima<TAB>105`, field 1 is `Ana` and field 2 is `Lima<TAB>105`. `-n` reads the leading non-digits as 0. Players with one-word names sort correctly because their field 2 is the number.

2. **Input format, `lib/merge.sh:6`:**
   `END { for (p in pts) printf "%s\t%d\n", p, pts[p] }`
   Output is `name<TAB>points`, so the separator is a tab and names keep their spaces. Merge is fine.

3. **Totals (verified by hand from the results files):**
   - Ana Lima: 40 + 35 + 30 = 105
   - Bo: 25 + 30 + 14 = 69
   - Dee: 31 + 18 + 20 = 69
   - Carla de Souza: 12 + 45 = 57
   - Eli: 8 + 27 + 3 = 38
   - Femi Okafor: 22 + 9 = 31

   Correct order: Ana 105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31.

4. **Current `sh repro.sh` output:** Bo 69, Dee 69, Eli 38, Ana Lima 105, Carla de Souza 57, Femi Okafor 31. This matches the explanation in item 1: the three multi-word names get key 0 and fall to the bottom, tie-broken alphabetically by first field (Ana, Carla, Femi). Eli and Bo/Dee are placed correctly, which is why the order looked "partly" right.

5. **Secondary issue, `lib/rank.sh:3` (`-k1,1`):** the alphabetical tie-break uses the same whitespace split, so for ties it compares only the first word of the name. It does not change this week's output (the tied players, Bo and Dee, are single-word names), but it would misorder ties between, for example, "Ana Lima" and "Ana Zed".

6. **Input files:** `results/chess.txt`, `results/go.txt`, `results/shogi.txt` all use `Name: points` lines with a `# week 48: <game>` header. Load (`lib/load.sh`) strips the header and produces tab-separated records. The results files look clean; I did not see malformed lines.

## Hypotheses
- **H1 (strong, consistent with the output):** The `sort` in `lib/rank.sh` needs a tab field separator. Proposed fix: `sort -t "$(printf '\t')" -k2,2nr -k1,1`, or use `-t` with a literal tab. Test: after the change, `sh repro.sh` should print Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31. A plain `-t "	"` with a literal tab character also works, but `printf` is more robust in a script.
- To reproduce the ordering without the full pipeline, run `printf 'Ana Lima\t105\nBo\t69\n' | sort -k2,2nr -k1,1` and compare with the `-t` version.

## Open questions
- Whether the team expects ties to be broken alphabetically by full name (my assumption, based on the comment in `lib/rank.sh:2`) or by something else. The comment says "ties keep alphabetical order", so full-name alphabetical order fits best.
- Whether any results file ever contains a tab inside a name. None do now.

## Where to look first
- `lib/rank.sh:3`: the sort key/separator bug. This is the fix location.
- `lib/merge.sh:6`: confirms the tab output format the sort must parse.
- `README.md:7-9`: documents the intended behaviour (most to fewest points).

## Not examined
- `lib/load.sh` in detail: I checked its output format only by reading the code, not by running it through the pipeline.
- `.git` history: not needed to locate the bug.
- Test scripts or a test harness: none found in the file list.
- I did not change any repository files. I ran only `sh repro.sh`.
