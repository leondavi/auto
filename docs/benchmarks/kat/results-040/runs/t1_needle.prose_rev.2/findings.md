# Findings

- **Summary:** The shortfall (1482913.27 - 1463391.02 = 19522.25) exactly equals the sum of 9 rows that `lib/parse.awk` rejected because their amount had a thousands separator (e.g. `1,204.50`). The fix belongs in the amount handling (parse.awk, or clean.awk before it), and nothing is lost silently, because the rejects are only logged as WARN lines.

## Observations

1. `lib/parse.awk:14` rejects any amount that is not a plain number:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   `lib/parse.awk:15`:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   `lib/parse.awk:16`: `    next`. The row is dropped and its value never reaches the total. A value like `1,204.50` fails the regex.
2. The log has 9 such lines. Their amounts are in `logs/ingest-2026-11-30.log`:
   - :166 `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - :322 `2026-11-30T02:08:42Z WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - :611 `2026-11-30T02:15:51Z WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - :754 `2026-11-30T02:19:17Z WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - :1025 `2026-11-30T02:26:30Z WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - :1203 `2026-11-30T02:31:12Z WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - :1463 `2026-11-30T02:37:45Z WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - :1605 `2026-11-30T02:41:30Z WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - :1786 `2026-11-30T02:46:45Z WARN  parse   row=78 dropped: amount "2,017.48" is not a number`
   With the commas removed, these add up to **19522.25** (checked with awk). That is exactly the reported gap, so I'm confident this is the whole cause.
3. The other drops in the log do not explain the gap. There are 36 `parse` drops with `bad date ""` or `empty id` (e.g. log line `2026-11-30T02:00:29Z WARN  parse   row=107 dropped: bad date ""`). Their amounts aren't logged, so their value can't be checked. The 19522.25 match suggests they carry no money, for example truncated or garbage rows.
4. Dedupe drops: 374 `WARN  dedupe  id=... dropped: duplicate id` lines. `lib/dedupe.awk:5` is `  if (seen[id]++) {`. This is intended behaviour per README ("duplicates (the bank's mirror re-sends rows) are dropped by transaction id"), and I saw no sign it is wrong.
5. The pipeline is `bin/ingest.sh:11-15`: `cat "$src"/*.csv | awk -f clean.awk | awk -f parse.awk 2>>"$log" | awk -f dedupe.awk 2>>"$log" | awk -f sum.awk > "$out/totals.txt"`.
   - `lib/clean.awk` strips CR, the header line and blank lines. It does not normalise amounts.
   - `lib/sum.awk:4` is `  total += $3`. It would sum fine once a clean number arrives.
6. The log also contains unrelated noise: 46 `ERROR upload  archive returned HTTP 503`, 43 `ERROR cache entry evicted`, 49 `WARN mirror after 5000ms`, and DEBUG/gc lines. I did not find these tied to the total.

## Hypotheses

- The bank started sending amounts with thousands separators (`1,204.50`). Because the file is `;`-separated, the comma is a thousands separator and not a field separator. To test: run `parse.awk` on a row like `X1;2026-11-30;Payee;1,204.50`. It should print the WARN. After the fix, it should output `X1;2026-11-30;1204.50`.
- Fix: in `lib/parse.awk`, strip `,` from `amount` before the regex check at line 14, e.g. `gsub(/,/, "", amount)` after line 5. This is safe only if comma is always a thousands separator. Do not blindly strip it if some rows might use a European decimal comma (`1204,50`). A stricter option is to accept `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` and strip the commas, and keep rejecting everything else.
- Consider making the "not a number" drop louder (non-zero exit or a summary count), since it silently lowered the total.

## Open questions

- Is the comma always a thousands separator? The 9 logged values all look like it (`1,204.50`, `5,000.00`), but I only see rows that were dropped.
- What was in the 36 `bad date ""` / `empty id` rows? The batch files are gone, so I can't confirm they have no value. The exact 19522.25 match makes that likely.
- Whether the bank also formats negative values like `-1,204.50` or `(1,204.50)`. Not visible in the log. The current regex accepts a `-` sign only.

## Where to look first

1. `lib/parse.awk:5` and `:14`: where the amount is trimmed and validated. This is where the fix belongs.
2. `lib/clean.awk`: an alternative place to normalise, but parse.awk already trims the amount, so it is the better home.
3. `logs/ingest-2026-11-30.log`: the 9 `is not a number` lines, as the regression evidence.

## Not examined

- Other lines of the log (DEBUG fetch/gc/cache, upload 503s, mirror warnings): they look like noise with no bearing on the sum.
- No tests or repro script exist, and the README and git history are minimal (a single commit). I ran only read-only awk on the log and changed no repo file.
