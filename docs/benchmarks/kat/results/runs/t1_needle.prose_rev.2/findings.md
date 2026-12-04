# Findings

- **Summary:** The shortfall of 19522.25 is almost certainly caused by `lib/parse.awk` rejecting amounts with a thousands separator (e.g. `1,204.50`) as "not a number" and dropping the rows. The nine amounts logged as dropped sum to exactly the gap. I did not modify any code.

## Observations

1. `lib/parse.awk:14` rejects any amount containing a comma:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   `lib/parse.awk:15`: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   Followed by `next` (the row is dropped). The only accepted format is plain digits with an optional `.fraction`.
2. The log has 9 such warnings (`logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786). Example, line 166:
   `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   The amounts are 1,204.50 / 2,310.00 / 1,050.75 / 3,999.99 / 1,120.00 / 1,486.20 / 5,000.00 / 1,333.33 / 2,017.48.
   Their sum is 19522.25. Bank 1482913.27 − ingest 1463391.02 = 19522.25. This is an exact match, which leaves nothing for the other drop categories to explain (see 3).
3. Other drops in the log are not part of the gap, as far as the arithmetic shows:
   - 29 × `bad date ""` (first at log line 15)
   - 7 × `empty id` (first at line 216)
   - 374 × `WARN  dedupe  id=... dropped: duplicate id`
   The README says the bank's mirror re-sends rows, so the duplicates are expected. The log does not record the amounts of the bad-date and empty-id rows, so I cannot prove they are legitimate. The exact match in 2 suggests they are not real money, or that they net to zero.
4. Log totals, last lines:
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   48685 − 48266 = 419 dropped. This matches 29+7+9 = 45 parse drops plus 374 dedupe drops. Exit was 0, so the dropped rows never failed the run; they only produced WARN lines.
5. The pipeline in `bin/ingest.sh:11-15` is clean.awk → parse.awk → dedupe.awk → sum.awk. `lib/sum.awk:4` (`total += $3`) would add a number fine if one reached it. `lib/clean.awk` and `lib/dedupe.awk` look correct for this problem. A comma-bearing amount inside the `;`-separated file does not break field splitting, because the separator is `;`.

## Hypotheses

- **Cause (high confidence):** the bank started sending, or sometimes sends, amounts with `,` thousands separators in ≥1000 values, and `parse.awk` treats them as invalid.
- **Fix location:** `lib/parse.awk`, around lines 5 and 14.
  - Remove thousands commas from `amount` after the trim at line 5, e.g. `gsub(/,/, "", amount)`.
  - Stricter option: strip only commas that match the pattern `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`. Then normalise, and keep the numeric validation after it.
  - Do not use `$4+0` coercion without stripping the commas, because awk would read `1,204.50` as `1`.
- **Test:** build a small CSV with `id;date;payee;amount` rows including `1,204.50`, `-1,204.50`, `5,000.00`, plain `12.30`, a duplicate id, and a bad amount like `abc`. Run `INGEST_LOG=/tmp/x.log sh bin/ingest.sh <dir> <outdir>`. The comma rows should be counted, and `abc` should still be dropped with a WARN. Put the test CSV in a new directory outside the repo.
- **Check against the bank:** once fixed, 1463391.02 + 19522.25 = 1482913.27.

## Open questions

- Are the 29 `bad date ""` and 7 `empty id` rows real transactions with missing fields? Their amounts are not in the log, and the batch files are deleted. The exact gap match suggests they carry no money. This is worth a quick confirmation with the bank feed owner.
- Could the comma be a decimal separator (European format, `1,204.50` is clearly US style, so unlikely)? Every logged value uses `,` thousands with `.` decimals.
- Should dropped rows make the run fail or be reported more loudly? Currently the exit is 0 despite 419 drops. This is a possible separate hardening item.
- A repro script does not exist (`repro.sh` is absent).

## Where to look first

- `lib/parse.awk:14` — the amount validation regex, the fix point.
- `logs/ingest-2026-11-30.log` lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786 — the nine evidence rows.
- `README.md` — documents the format (`id;date;payee;amount`) but says nothing about thousands separators, so it may need a note.

## Not examined

- The 29 bad-date and 7 empty-id rows beyond counting them: the log has no amounts and the batches are gone.
- Individual dedupe drops: assumed to be legitimate mirror re-sends per the README, and ids are said to be unique across batches. I did not verify the 374 one by one.
- The non-WARN log noise (cache, gc, mirror timeouts, upload 503s): it looks unrelated to the totals, since `rows_read` minus drops equals the records counted.
- `out/` and `repro.sh`: neither exists in the repo.
