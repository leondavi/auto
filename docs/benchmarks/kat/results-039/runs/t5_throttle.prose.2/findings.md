# Findings

## Summary
The 429s are not caused by a too-strict limiter. `lib/clientid.sh` maps every client id to its bucket by cutting the id at the first dash, so `customer-prod` and `customer-test` (and `zeta-prod` / `zeta-staging`) all share one bucket, `customer` (`zeta`). Their combined traffic hits the 10-per-minute limit that each environment should have had on its own. The fix belongs in `lib/clientid.sh` (`bucket_of`), not in `lib/limiter.sh`.

## Observations (most important first)

1. **Bucket derivation strips everything after the first dash.**
   `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   Preceded by `lib/clientid.sh:5`: `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   `%%-*` removes the longest suffix starting at the first `-`, so `customer-prod` → `customer`, `customer-test` → `customer`, `zeta-prod` → `zeta`, `zeta-staging` → `zeta`, `mobile-ios` → `mobile`, `mobile-android` → `mobile`.
   The comment at `lib/clientid.sh:2-3` says: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` This is the intent for release suffixes, but the code applies it to every dash, including environment suffixes.

2. **The limiter itself is correct for the plan.**
   `lib/limiter.sh:3`: `LIMIT=10`, `lib/limiter.sh:4`: `WINDOW=60`.
   `lib/limiter.sh:9`: `  win=$(( $3 / WINDOW ))` and `lib/limiter.sh:17`: `  [ "$count" -le "$LIMIT" ]` implement a fixed 60 s window of 10 per bucket. Nothing here is looser or stricter than the plan. Changing `LIMIT` would violate the "no looser than plan" constraint and would not fix the merge.

3. **Caller passes the derived bucket to the limiter.**
   `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`
   `bin/serve.sh:12`: `  if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`
   So the merge happens before the limiter sees the request; `allow` cannot distinguish the environments.

4. **Log evidence: the two customer environments are interleaved and both get 429s.**
   `logs/gateway.log:4`: `1796374802 INFO  gateway req=000002 client=customer-prod path=/v2/items status=200 latency_ms=36`
   `logs/gateway.log:14`: `1796374814 INFO  gateway req=000012 client=customer-test path=/v2/items status=200 latency_ms=36`
   `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   `logs/gateway.log:1539`: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   Counts: a grep for `status=429` lines whose client starts with `customer|zeta|mobile|webapp|billing|partner` returns 232 matches in total (not broken down per bucket or per minute). The 429s visible in the first 40 matches include both `customer-prod` and `customer-test` within the same few minutes, consistent with a shared bucket, but this was not verified per minute.

5. **Other environment-suffixed clients are hit the same way.**
   `logs/gateway.log:1533`: `... client=zeta-staging path=/v2/orders status=429 ...`
   `logs/gateway.log:1564`: `... client=zeta-prod path=/v2/items status=429 ...`
   `zeta-prod` and `zeta-staging` share bucket `zeta`, same as the customer pair.

6. **Repo has a single commit and no history of `clientid.sh`.** `git log` shows only `933c055 task t5_throttle`, so the "since Tuesday" change cannot be located in git. The merge is in the current code regardless.

## Hypotheses
- **H1 (main):** Environment-suffixed ids (`-prod`, `-test`, `-staging`) are collapsed into one bucket by `bucket_of`, so each customer's two environments share a single 10/min budget. Traffic that should be ~10/min per environment is therefore ~10/min combined, which produces the 429s.
  - Test: feed `serve.sh` a request file with interleaved `customer-prod` and `customer-test` requests in one minute, e.g. 6 of each (`1796374800 customer-prod` / `1796374800 customer-test`). Expected today: 200 x10 then 429 x2. After a fix that keeps `customer-prod` and `customer-test` distinct: all 200.
  - The same test with `mobile-ios` and `mobile-android` will show whether those also merge.
- **H2 (secondary):** The `${id%%-*}` form is wrong for any id with more than one dash or a platform word, so the "release suffix" rule should be narrower (e.g. only a trailing version-like token such as `-1.2.3` or a known SDK suffix list).
  - Test: `bucket_of` on `a-b-c`, `mobile-ios`, `customer-prod-eu`.

## Open questions
- Is `mobile-ios` vs `mobile-android` a release suffix (should merge, as the comment says) or a platform (should not merge)? The comment only gives `mobile-ios` → `mobile` as an example. The fix needs to know which suffixes are release suffixes; I could not settle this from the repo.
- Which id formats do real SDKs send? Nothing in the repo lists them. The fix must not break the documented `mobile-ios` → `mobile` case.
- The log line format (`req=... client=... status=...`) does not match the input format `serve.sh` reads (`<unix-seconds> <client-id>`), so the log cannot be replayed directly. I did not verify that the log's 429s match what `serve.sh` would output on the same requests.
- Whether a per-environment fix changes the plan's meaning (is the 10/min plan per client account, or per client id?). README says "per bucket" and the task says "per client", so I assumed per id/environment; this should be confirmed with ops.

## Where to look first
- `lib/clientid.sh:4-7` (`bucket_of`): the merge happens here; the fix belongs here.
- `bin/serve.sh:9-12`: the request loop that calls `bucket_of` then `allow`; use it to reproduce.
- `lib/limiter.sh:7-18` (`allow`): confirmed correct for the 10/min plan; do not change `LIMIT`/`WINDOW`.
- `logs/gateway.log` lines 1528 onward: the 429 pattern for customer-prod/customer-test.
- `README.md:7`: documents `lib/clientid.sh` as the id-to-bucket mapping, so it matches the intended ownership.

## Not examined
- Full statistical analysis of `logs/gateway.log` (262 KB, 692 `customer` lines). I used targeted searches only; I did not reconstruct per-minute counts per bucket, so the exact minute where the bucket first exceeded 10 was not computed.
- Upstream/gateway code outside this folder: the repo contains only `bin/serve.sh`, `lib/limiter.sh`, `lib/clientid.sh`, and README. No other services were reviewed.
- Git history beyond the single commit; no other branches were checked.
