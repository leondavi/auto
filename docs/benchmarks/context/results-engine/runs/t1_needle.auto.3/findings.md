# Findings

**Summary:** Cause found and checked against the numbers. `lib/parse.awk` rejects amounts written with a thousands-separator comma (e.g. `1,204.50`) as "not a number" and drops the row. The 9 rows dropped this way on 2026-11-30 add up to exactly 19522.25, which is the whole gap (1482913.27 − 1463391.02 = 19522.25). The fix belongs in `lib/parse.awk`.

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` — this regex allows no commas, so rows with a comma in the amount are dropped at `lib/parse.awk:15-16`.
2. The log has 9 such drops, for example `logs/ingest-2026-11-30.log:166` — `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`. The others are at log lines 322, 611, 754, 1025, 1203, 1463, 1605 and 1786, with amounts 2,310.00, 1,050.75, 3,999.99, 1,120.00, 1,486.20, 5,000.00, 1,333.33 and 2,017.48. With the commas removed, the 9 amounts sum to **19522.25**, the exact shortfall. Checked with: `awk '/is not a number/{s=$0;sub(/.*amount "/,"",s);sub(/".*/,"",s);gsub(/,/,"",s);t+=s}END{printf "%.2f\n",t}' logs/ingest-2026-11-30.log`
3. The other drops in the log appear to be legitimate. There are 374 `dedupe ... duplicate id` lines (mirror re-sends; the README at `README.md:8-10` says ids are unique). There are 7 `empty id` and 29 `bad date ""` lines, which look like junk or blank-field rows. Since the comma drops alone account for the whole gap, none of these are needed to explain it.
4. Fields are separated by `;` (`lib/parse.awk:2` `BEGIN { FS = ";"; OFS = ";" }`), so a comma inside the amount is a thousands separator, not a field split.
5. `lib/sum.awk:4` `  total += $3` — awk would read `1,204.50` as 1, so the commas must be removed in parse.awk before the amount is passed on. Allowing them in the regex is not enough.

## Fix (where it belongs)
In `lib/parse.awk`, after the trim at line 5, strip thousands separators from `amount`, for example `gsub(/,/, "", amount)`. A stricter version accepts only the `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` form and then strips the commas. Keep the existing validation so values that really aren't numbers are still dropped.

## Hypotheses
None open; the cause is shown by the exact match.

## Open questions
- Do other formats ever appear, such as `1.204,50` or currency symbols? None appear in this log.
- `bin/ingest.sh` sends clean.awk's stderr nowhere special and doesn't log per-file totals. That doesn't matter for this bug.

## Where to look first
`lib/parse.awk` lines 4-16.

## Not examined
I did not check the INFO/DEBUG noise lines (mirror timeouts, upload or cache errors) one by one. They come from other components and don't affect the data path in `bin/ingest.sh`. There are no batch files, so I could not do an end-to-end rerun. A test could use a synthetic CSV with `sh bin/ingest.sh <dir> <outdir>`.
