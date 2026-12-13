# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients (customer-prod and customer-test, zeta-prod and zeta-staging) share one bucket and share the 10/min limit. The fix belongs in `lib/clientid.sh`. Leave `LIMIT=10` alone.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`. This drops everything from the first `-`, so `customer-prod` and `customer-test` both become `customer`. The comment at lines 1-3 says the intent was only to fold release suffixes (`mobile-ios` -> `mobile`).
2. `lib/clientid.sh:5`: `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`. Lowercasing is intended (ids are case-insensitive) and is not the bug.
3. `lib/limiter.sh:3`: `LIMIT=10` and `lib/limiter.sh:4`: `WINDOW=60`. The window logic is a plain fixed window (lines 7-18) and looks correct: count per bucket, reset when the window number changes. It matches the plan of 10 per client per minute.
4. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`. Every request is bucketed through `bucket_of`, so the merge hits every caller.
5. The log's limiter debug lines show merged buckets with counts above 10:
   - `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   - `logs/gateway.log:1533`: `1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`
   - `logs/gateway.log:1534`: `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`
   - `logs/gateway.log:1539`: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   - `logs/gateway.log:1540`: `1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10`

   The same window (29939605) has customer-test and customer-prod both counting into bucket `customer`. That explains why both environments were cut off together.
6. Status counts by client in the log (awk tally of the `client=` and `status=` fields):

   | client | 200 | 429 |
   |---|---|---|
   | customer-prod | 249 | 67 |
   | customer-test | 219 | 45 |
   | zeta-prod | 245 | 57 |
   | zeta-staging | 239 | 63 |
   | webapp | 269 | 0 |
   | partner42 | 268 | 0 |
   | mobile-ios | 270 | 0 |
   | mobile-android | 291 | 0 |
   | billing-svc | 318 | 0 |

   Only the clients that share a dash prefix with a sibling client get 429s, apart from the mobile and billing ones (see open questions). The 429s start around line 1528, in window 29939605.

## Hypotheses
- Cause: the over-broad suffix stripping in `bucket_of` (observation 1). It is nearly proven by the log. To confirm it, create a requests file with 6 lines `T customer-prod` and 6 lines `T customer-test` at the same second `T`, then run `sh bin/serve.sh <file>`. The 11th and 12th requests get 429 today. After the fix they should all be 200, because each client stays under 10.
- Fix direction: stop treating every dash suffix as a release suffix. Options:
  - Strip only a known release-suffix form, for example a version-like suffix such as `-v2` or `-1.2.3`. This depends on what the SDKs actually send.
  - Keep the full lowercased id as the bucket, and add an explicit alias map for the SDK ids that must fold together.

  Do not raise `LIMIT`.
- Also check the opposite risk: if `mobile-ios` and `mobile-android` should be separate clients, today's folding is wrong for them too.

## Open questions
- Which suffixes are genuine release suffixes that must still fold? The only example given is `mobile-ios` -> `mobile`, and `ios` is not a release number. I found no spec in the repo.
- `mobile-ios`, `mobile-android` and `billing-svc` have no 429s. I did not check whether that is only because their volume stays under 10 per minute per bucket. I did not count the per-window volume by bucket.
- Why "since Tuesday"? The repo has a single commit (`42ad222 task t5_throttle`), so there is no history to show when `clientid.sh` changed. It could be a new client id naming scheme, such as new `-prod` and `-test` ids, rather than a code change.

## Where to look first
1. `lib/clientid.sh`: the fix goes here (`bucket_of`).
2. `bin/serve.sh`: the replay harness, used to reproduce and verify. Run `sh bin/serve.sh <requests-file>`.
3. `lib/limiter.sh`: only to confirm that it should stay untouched.

## Not examined
- Full per-window and per-bucket counts from the log beyond the samples above. A sample was enough to establish the cause.
- `.git` internals and the `repro.sh` helper. No `repro.sh` exists in the repo.
- Latency and health lines in the log, which are unrelated to throttling.
