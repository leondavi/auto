# Findings

- **Summary:** The shortfall is explained exactly by 9 rows that `lib/parse.awk` dropped because the amount had a thousands separator (e.g. `1,204.50`). Their amounts sum to 19522.25, which equals 1482913.27 − 1463391.02. The fix belongs in the amount handling of `lib/parse.awk`.

## Observations

1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This regex rejects any amount containing a comma. The next line, `lib/parse.awk:15`, is `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`, and then `next` drops the row. Dropped rows are never summed.
2. The log has 9 such drops, `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605 and 1786. Each reads `... WARN  parse   row=N dropped: amount "X" is not a number`. The amounts are 1,204.50; 2,310.00; 1,050.75; 3,999.99; 1,120.00; 1,486.20; 5,000.00; 1,333.33; 2,017.48.
   - I summed them with commas removed (awk): **19522.25**.
   - Bank 1482913.27 − ingest 1463391.02 = 19522.25. The match is exact.
3. `logs/ingest-2026-11-30.log:` (the `sum` line, near the end) — `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`. The final line is `INFO  done    exit=0 rows_read=48685`. The run exited 0 despite the drops, so nothing signalled a problem. The drops are only WARN lines on stderr.
4. Other `WARN parse` drops in the log: 29 `bad date ""`, 7 `empty id`. These look like malformed rows, and I did not check whether they carry money. See the open questions.
5. `lib/dedupe.awk:5` — `  if (seen[id]++) {`. This drops repeat ids. There are 374 `WARN dedupe` lines. README.md says "Transaction ids are unique across all batches" and that the bank mirror re-sends rows, so dropping duplicates is intended.
6. `lib/clean.awk:2-4` strips `\r`, the header line and blank lines. It does not touch amounts.
7. `bin/ingest.sh:11-15` — `cat "$src"/*.csv | awk -f clean.awk | awk -f parse.awk 2>>"$log" | awk -f dedupe.awk 2>>"$log" | awk -f sum.awk > "$out/totals.txt"`. `set -eu` has no `pipefail`, but that is not the cause here.
8. `lib/sum.awk:4` — `  total += $3`. This is plain float addition and is fine for the cause found.

## Hypotheses

- **Cause (very likely, numerically confirmed):** the bank's export sometimes writes amounts with a thousands separator, as `1,204.50`. `lib/parse.awk:14` treats these as non-numeric and drops the rows.
- **Fix:** in `lib/parse.awk`, strip the thousands commas from `amount` before validation, for example `gsub(/,/, "", amount)` right after the trim at line 5. Then emit the cleaned amount, which `print id, date, amount` at line 18 already does.
  - Better still, accept only well-formed groupings, e.g. `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` or a plain number. awk may not support `{n}` intervals, so check on this system's awk.
  - Do not just remove every comma blindly if a comma could be a decimal separator (`1,204` vs `1,50`). All 9 samples use the comma as a thousands separator with a `.` decimal.
- **Test:** build a small CSV with a row such as `TX-1;2026-11-30;Acme;1,204.50` and run `sh bin/ingest.sh <dir> <outdir>`. Before the fix, `total` omits it and a WARN is logged. After the fix, it is included. Run `sh repro.sh` only if that script exists (it doesn't now).

## Open questions

- Whether the 29 `bad date ""` and 7 `empty id` drops hide real money. They come from a different failure, and I could not check them because the batch files are gone. The 9 comma rows already account for the whole gap to the cent, so these rows probably carry no amount that the bank counts, or they are legitimately excluded. I did not verify that.
- Could amounts like `1.204,50` (European style) appear? The log shows none among the 9 drops.
- Whether the quoted amount in the log is the raw field. It is post-trim, since parse.awk trims `amount` before the check.
- The comma amounts are in quoted-looking fields in the log only because the log quotes them. I could not see the raw CSV, so I don't know whether the source fields were wrapped in CSV quotes. The FS is `;`, so quotes would not matter to splitting but would make the regex fail as well. The log would show `"` characters inside the quoted amount if so, and it does not.

## Where to look first

1. `lib/parse.awk` lines 5 and 14, the amount trim and numeric validation. This is where the fix goes.
2. `logs/ingest-2026-11-30.log`, `WARN  parse` lines with `is not a number` (grep it), as evidence.
3. `bin/ingest.sh` is optional: consider making dropped rows visible. For example, count parse drops and exit non-zero or write a summary to the totals file. That is a hardening step, not the cause.

## Not examined

- The `DEBUG`, `cache`, `gc`, `fetch`, `mirror` and `upload` log noise (ERROR upload 503s, stale cache evictions, mirror timeouts). The totals and the `done exit=0` line show the run completed, and the 9-row sum already explains the whole gap, so these are likely unrelated.
- The `INFO progress` lines and the dedupe warnings in detail. Dedupe drops look like intended mirror re-sends. I did not check each dropped duplicate for a differing amount against the first copy, which the logs cannot show.
- No files were run through the pipeline, since the batch files are gone. Nothing in the repository was changed.
