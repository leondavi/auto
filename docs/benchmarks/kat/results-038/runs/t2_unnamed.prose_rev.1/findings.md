# Findings

- **Summary:** The bug is in `lib/rank.sh`. `sort` splits fields on whitespace, but the data is tab-separated and names can contain spaces. Load and merge are correct. I did not edit any file or test the fix.

- **Observations:**
  - `lib/rank.sh:3`: `sort -k2,2nr -k1,1`. There is no `-t`, so `sort` splits fields on blank-to-nonblank transitions. For the line `Ana Lima<TAB>105`, field 1 is `Ana` and field 2 is `Lima<TAB>105`. That field is non-numeric, so `n` reads it as 0. Single-word names (Bo, Dee, Eli) have their points as field 2 and sort correctly.
  - `sh repro.sh` output: Bo 69, Dee 69, Eli 38, Ana Lima 105, Carla de Souza 57, Femi Okafor 31. The multi-word names sort by key 0 and land after the single-word names. Ana is 4th, Carla is 5th and Femi is 6th. This matches the bug.
  - Totals computed by hand from `results/*.txt`: Ana 40+35+30=105, Bo 69, Carla 12+45=57, Dee 69, Eli 38, Femi 31. They match the `merge.sh` output, so merge and load are fine.
  - The header comment at `lib/rank.sh:2` says ties keep alphabetical order. The expected order is Ana 105, Bo 69, Dee 69, Carla 57, Eli 38, Femi 31.
  - `lib/merge.sh:6` emits `p, pts[p]` joined by a tab (`printf "%s\t%d\n"`). `lib/format.sh:3` uses `awk -F'\t'`, so it handles spaces correctly.

- **Hypotheses:** Cause: `sort` uses the default field separator. Fix: `sort -t "$(printf '\t')" -k2,2nr -k1,1`. POSIX `sh` has no `$'\t'`, and `lib/load.sh:3` already uses the `tab=$(printf '\t')` idiom. To test, run `sh repro.sh` and expect the order above. You can also run `sh lib/merge.sh` on the loaded data and pipe it to `sh lib/rank.sh` to confirm the order before and after.

- **Open questions:** None significant. Ties (Bo and Dee at 69) should come out alphabetical with the fix. I did not run it.

- **Where to look first:** `lib/rank.sh` (one-line fix). `README.md` is worth a glance for documented expectations.

- **Not examined:** `README.md` (not read). `.git` history (a single commit). Behaviour with names that contain tabs, or with locale-dependent collation in `sort -k1,1`.
