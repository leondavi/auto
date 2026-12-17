# Findings: throttling of customer-prod / customer-test

## Summary

The limiter itself is not the problem; its 10-per-minute limit is correct. The bug is in client-id bucketing: `bucket_of` strips everything after the first dash, so distinct clients such as `customer-prod` and `customer-test` (and `zeta-prod` and `zeta-staging`) are counted against one shared bucket (`customer`, `zeta`) and share one budget of 10 requests per minute. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **Bucket function strips the environment suffix** (most important). `lib/clientid.sh:4-6`:
   - `bucket_of() {`
   - `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   - `  printf '%s' "${id%%-*}"`

   `${id%%-*}` removes the longest suffix matching `-*`, i.e. everything from the first dash. So `customer-prod` and `customer-test` both become `customer`. The comment at `lib/clientid.sh:2-3` says the suffix is a "release suffix" (example `mobile-ios` -> `mobile`), but the code does not check that; it treats any dashed part as a suffix. The same applies to `zeta-prod` and `zeta-staging` -> `zeta`.

2. **Limiter logic is per bucket and looks correct.** `lib/limiter.sh:3-4`: `LIMIT=10` and `WINDOW=60`. `lib/limiter.sh:9-17` implements a fixed window keyed by `win=$(( $3 / WINDOW ))`, increments the count stored in `$1/$2`, and returns success while `count <= LIMIT`. It never sees the raw client id, only the bucket it is given. Ops' "too strict" theory does not match: the limit of 10 per client per minute is what the plan says.

3. **Caller passes the bucket, not the client id.** `bin/serve.sh:11-12`: `bucket=$(bucket_of "$client")` and `if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`. So every request, regardless of environment, goes through `bucket_of` before the limiter.

4. **Log evidence of shared budget.** `logs/gateway.log` (no line numbers beyond those shown):
   - `1528:1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `1539:1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   - `1533:1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`
   - `1564:1796376358 WARN  gateway req=001540 client=zeta-prod path=/v2/items status=429 latency_ms=118`

   Both `customer-prod` and `customer-test` appear as 429 within the same few seconds (lines 1528-1569), and `zeta-prod` / `zeta-staging` do too. Early in the log (e.g. line 4, `client=customer-prod ... status=200`, and line 14, `client=customer-test ... status=200`) they are still under the budget, consistent with a shared count filling up.

5. **Scale.** `logs/gateway.log` has 232 lines with `status=429` and about 580 lines mentioning customer clients. I did not tally per-bucket counts.

## Hypotheses

- **H1 (main):** Distinct environments of the same product collapse into one bucket because of `bucket_of` (`lib/clientid.sh:6`). Each product bucket then gets 10 requests/minute total, so `customer-prod` and `customer-test` together are cut off together, matching the report.
  - **Test:** Write a small replay file with one request per line (`<unix-seconds> <client-id>`) containing, say, 6 `customer-prod` and 6 `customer-test` requests in the same minute, and run `sh bin/serve.sh <file>`. Under the current code, requests 11-12 should print `429`. Note: the replay tool requires a file path, so the file must be created outside the repo; do not redirect output to `/tmp` in a headless run.
  - **Also test:** `sh -c '. lib/clientid.sh; bucket_of customer-prod; bucket_of customer-test'` should print `customer` twice.
- **H2 (less likely):** The fix should keep only a real release suffix (e.g. a version like `-1.2` or `-v3`) and not strip environments/platforms. Any change must keep `LIMIT=10` and `WINDOW=60` untouched. Note that stripping nothing (use the id as-is, lowercased) is also consistent with the comment's case-insensitivity requirement, and would not loosen the limit for any single client id.

## Open questions

- Which suffixes are actually release suffixes? The comment only gives `mobile-ios` -> `mobile` as an example. Whether `mobile-ios` and `mobile-android` should share a budget is a product decision I could not settle from the repo.
- Whether the "since Tuesday" start date matches a change: `git log` shows only one commit (`6743639 task t5_throttle`), so there is no history to diff against. I could not confirm when the suffix stripping was introduced.
- Whether anything upstream (SDKs) sends ids with a release suffix; the log only shows plain ids.

## Where to look first

1. `lib/clientid.sh:4-6`: the bucketing function; this is where the fix belongs.
2. `bin/serve.sh:11-12`: confirms that `bucket_of` is applied to every request before the limiter.
3. `lib/limiter.sh:3-17`: confirms the limit and the per-bucket fixed-window logic; should not need changes.
4. `logs/gateway.log` lines 1528-1583: the cut-off window for customer and zeta clients.

## Not examined

- I did not run `sh bin/serve.sh` or any replay. My shell was limited to file reads and search, and I did not want to write scratch files outside the repo. The H1 test above is therefore unverified by execution.
- I did not tally the full log for 429 counts per bucket or per client; I only sampled the first 12 matches and a few specific lines.
- `.git` history beyond the single commit: not examined (only one commit exists).
- No file in the repository was modified. `findings.md` is the only file created.
