# Findings: weekly leaderboard misordered

**Summary:** The bug is in the ranking stage. `lib/rank.sh` sorts with `sort`'s default whitespace field splitting, but the records it receives are tab-separated names that can contain spaces. For any multi-word name, the sort key `-k2,2` picks up the second word of the name (e.g. "Lima") instead of the points, so the points are read as 0. Those players sink to the wrong place. Ana Lima (105) is printed 4th, and Carla de Souza (57) is 5th instead of 4th. No file was changed.

**Observations** (most important first)

1. `lib/rank.sh:3` — `sort -k2,2nr -k1,1`
   Default field separator is blank-to-non-blank transition, not tab. The input from `lib/merge.sh` is `name<TAB>points`, e.g. `Ana Lima<TAB>105`. With whitespace splitting, field 2 of `Ana Lima<TAB>105` is `Lima`, which numeric-sorts as 0. Field 2 of `Bo<TAB>69` is `69` (no space in the name), so single-word names sort correctly. Affected: Ana Lima (field 2 = "Lima"), Carla de Souza (field 2 = "de"), Femi Okafor (field 2 = "Okafor"). All three sort as 0.
   Also `-k1,1` tie-breaks on field 1, which for multi-word names is only the first word; this doesn't change the current output but is wrong in the same way.

2. `lib/rank.sh:2` — `# Order players by points, most first; ties keep alphabetical order.`
   The comment states the intent; the code does not implement it for names containing spaces.

3. `lib/merge.sh:3` — `awk -F'\t' '`
   and `lib/format.sh:3` — `awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'`
   The rest of the pipeline uses a tab separator, which is correct. Only `rank.sh` is inconsistent with it. So the fix belongs in `rank.sh`, not in merge/format.

4. `bin/leaderboard.sh:8-12` — pipeline order is `cat results/*.txt | load.sh | merge.sh | rank.sh | format.sh`. Totals are correct before ranking (see below), so the problem is not in load/merge.

**Evidence (run in this session, read-only)**

- `sh repro.sh` output:
  ```
   1. Bo                        69
   2. Dee                       69
   3. Eli                       38
   4. Ana Lima                 105
   5. Carla de Souza            57
   6. Femi Okafor               31
  ```
- Totals computed by hand from `results/*.txt` match merge output: Ana 40+35+30=105, Bo 25+30+14=69, Dee 31+18+20=69, Eli 8+27+3=38, Carla 12+45=57, Femi 22+9=31. So load/merge are producing correct totals.
- Feeding tab-separated sample data straight into `sh lib/rank.sh` (bypassing repro) reproduces the same wrong order:
  input `Ana Lima\t105`, `Bo\t69`, `Dee\t69`, `Carla de Souza\t57`, `Eli\t38`, `Femi Okafor\t31` →
  `Bo 69`, `Dee 69`, `Eli 38`, `Ana Lima 105`, `Carla de Souza 57`, `Femi Okafor 31`.
- Expected correct order: Ana Lima 105, Bo 69, Dee 69, Carla de Souza 57, Eli 38, Femi Okafor 31.

**Hypotheses**

- H1 (strong, consistent with all evidence): `rank.sh` needs an explicit tab field separator, e.g. `sort -t "$(printf '\t')" -k2,2nr -k1,1` (or `sort -t$'\t'` if the shell supports it; `sh` is POSIX so use the printf form). Test: rerun `sh repro.sh`; expected output above with Ana Lima 1st, Bo 2nd, Dee 3rd, Carla 4th, Eli 5th, Femi 6th.
- Note for the fixer: with `-t` tab, the `-k1,1` tiebreak will compare full names, so Bo < Dee alphabetically as required.
- Check whether `LC_ALL`/locale affects `-k1,1` ordering for accented names — not tested.

**Open questions**

- None blocking. Whether the intended tie-break is case-sensitive or locale-aware was not specified; current data has no ties that depend on that (only Bo/Dee at 69, which sort the same either way).

**Where to look first**

- `lib/rank.sh:3` — the one-line fix site.
- `repro.sh` and `bin/leaderboard.sh` — to confirm end-to-end after the fix.

**Not examined**

- `results/*.txt` byte-level content (hidden characters, CRLF). I read the files with `cat -n`; `cat -A` was refused by the sandbox, so trailing whitespace/CR was not checked directly. The load stage strips trailing whitespace and the totals reconcile, so this is unlikely to matter, but it is unverified.
- Git history (`git log` shows a single commit `ff8fb90 task t2_unnamed`); not relevant to the defect.
- The `README.md` says "prints them from most to fewest points" — consistent with the intended behaviour; not a separate defect.
