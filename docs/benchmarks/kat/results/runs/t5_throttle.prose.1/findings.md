# Findings: throttling of customer-prod / customer-test (and zeta-prod / zeta-staging)

## Summary

The limiter is not too strict. `LIMIT=10` per 60 s matches the plan. The 429s come from the client-id-to-bucket mapping in `lib/clientid.sh`: `bucket_of` cuts the id at the first dash, so every `customer-*` id shares one bucket (`customer`) and every `zeta-*` id shares one bucket (`zeta`). Both environments of a customer draw from one 10/min budget, which is why they are cut off together. The fix belongs in `lib/clientid.sh` (`bucket_of`), not in `lib/limiter.sh`.

## Observations

1. **The bucket function merges environments.** `lib/clientid.sh:6`:
   `  printf '%s' "${id%%-*}"`
   This removes everything from the first dash onward, so `customer-prod`, `customer-test` → `customer`, and `zeta-prod`, `zeta-staging` → `zeta`. The comment above it, `lib/clientid.sh:2-3`, says the stripping is meant only for "a release suffix after a dash ("mobile-ios" -> "mobile")".

2. **The limit itself matches the plan.** `lib/limiter.sh:2-4`:
   `# The plan says 10 per client per minute. (Ops asked whether 10 is too strict.)`
   `LIMIT=10`
   `WINDOW=60`

3. **The serve loop uses the bucket for the limit check.** `bin/serve.sh:11-12`:
   `  bucket=$(bucket_of "$client")`
   `  if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`
   So the merged bucket is what gets counted.

4. **The log shows exactly the two collisions.** `logs/gateway.log:1528-1529`:
   `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   and `logs/gateway.log:1533-1534`:
   `1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`
   `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`
   The `count` in the DEBUG line is the bucket's count (customer-prod and customer-test together), already above 10.

5. **429 counts per client id (whole log, 2599 request lines, 232 are 429):**
   customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. No other client id received a 429. The DEBUG lines split as bucket=customer 112 (= 67 + 45) and bucket=zeta 120 (= 57 + 63). This matches the report that both environments of one customer were cut off together.

6. **Per-minute attempts, computed from the log:** when ids are merged by the current prefix rule, 110 bucket-minutes have more than 10 attempts. (Full ids: 25 client-minutes have more than 10 attempts. Some of these are unrelated to the merge, which is what the next point is about.) Note: `attempts` here counts every request line, including the 429s.

7. **Anomaly the merge does not explain:** the log has 200s above 10 in one client-minute for ids that share no bucket with another id. Examples (`client-minute` as `id windowStart`): `partner42 29939593` has 16 allowed (200) requests; `billing-svc 29939584` has 13 allowed; `billing-svc 29939599` has 13 allowed. These ids have a single-id bucket under the current code (`partner42`, `billing`), so the limiter as written would have returned 429 after the 10th. Either the production gateway ran different code/window alignment, or the log's statuses are not produced by this exact limiter. This needs to be settled before trusting exact replay numbers.

8. **Denied requests also consume the window.** `lib/limiter.sh:15-16`:
   `  count=$((count + 1))`
   `  echo "$win $count" > "$f"`
   The increment and write happen before the check on line 17 (`  [ "$count" -le "$LIMIT" ]`), so denied requests are counted too. The DEBUG counts in the log go well above 10 (up to 19). This is a secondary behaviour, not the cause; it is not obviously wrong for a fixed window, but it means a client that keeps retrying stays over the limit for the rest of the window.

9. **The same collision class exists for `mobile-*`.** `mobile-ios` and `mobile-android` both map to `mobile`. The log has no DEBUG lines for `mobile` (DEBUG is only emitted on 429s), and neither mobile id received a 429, so the impact is unmeasured here. Calling `mobile-ios` → `mobile` as a "release suffix" also looks like a mislabel: a platform suffix is not a release.

10. **Git history gives no timing.** `git log` has one commit (`1b8344c task t5_throttle`), so it cannot show when `bucket_of` changed. "Since Tuesday" is not confirmed by the repo. The log covers about 45 minutes (timestamps 1796374801 to 1796377475); the first 429 is at 1796376330.

## Hypotheses

- **H1 (main, strongly supported):** `bucket_of` merges `<customer>-<env>` and `<zeta>-<env>` ids into one bucket, so one plan's budget (10/min) is shared across environments. The `customer` and `zeta` DEBUG counts are above the limit exactly where the 429s occur.
- **Test for H1:** change `bucket_of` (or temporarily remove the `%%-*` stripping) so `customer-prod` and `customer-test` get different buckets, then replay the log's request timeline through `sh bin/serve.sh <file>`. Expect the `customer-*` and `zeta-*` 429s to disappear, and expect 429s only where one full id exceeds 10 in a minute.
- **H2 (to check):** any release-suffix stripping in the fix should be narrow. The comment describes release suffixes, but the only example is a platform suffix. Confirm what the SDKs actually send before keeping any stripping.

## Open questions

- Which id shapes really carry a release suffix (versus an environment or platform suffix)? Nothing in the repo documents the id format. Ops or the SDK owners need to say.
- Why does the log show 200s above 10 per minute for single-id buckets (`partner42`, `billing-svc`)? This is item 7. It may mean the logged statuses are not the output of this limiter.
- Does `mobile-ios` / `mobile-android` need to share a budget? Not determinable from the log.
- When did `bucket_of` change? Not determinable from the repo (single commit).

## Where to look first

- `lib/clientid.sh:4-7` (`bucket_of`): the cause. The fix is here.
- `bin/serve.sh:9-12`: the only caller of `bucket_of` in the repo; it is the replay harness, so a fix can be checked by replaying `logs/gateway.log` through it (it needs a file in `<unix-seconds> <client-id>` form, which must be extracted from the log).
- `lib/limiter.sh:3-4`: LIMIT and WINDOW. These are correct for the plan and should not change.
- `README.md:6-7`: describes the bucket as "turns the client id a request carries into the limiter's bucket name", which is the intended contract.

## Not examined

- I did not run a replay. Writing the extracted request file to `/tmp` was refused (output redirect outside the working directory), and `bin/serve.sh` needs that file as input. The replay is therefore not done; the counts above come from `grep`/`awk` over `logs/gateway.log`.
- I did not look for other callers of `bucket_of` or other rate-limit code outside `lib/` and `bin/`. There are no other files in the repo.
- I did not check the log's `latency_ms` or `upstreams` fields; they are unrelated to the 429s.
- No files in the repository were changed.
