# Findings: excess 429s

**Summary:** The limiter itself (LIMIT=10, 60 s window) is correct. The bug is in how client ids map to buckets: `bucket_of` strips everything after the *first* dash. That puts different clients in one bucket (customer-prod + customer-test → `customer`, zeta-prod + zeta-staging → `zeta`), so they share one 10/min allowance. The fix belongs in `lib/clientid.sh`. Leave `lib/limiter.sh` alone.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`: removes the longest `-*` suffix, which means every character from the first dash onward.
2. `lib/clientid.sh:2-3` — `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The intent covers only release suffixes. Environment names like `-prod`, `-test` and `-staging` are a different thing.
3. The log shows the merged buckets. `logs/gateway.log:1528-1529`:
   `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   `logs/gateway.log:1533-1534`: `client=zeta-staging ... status=429` → `bucket=zeta ... count=19 limit=10`.
4. 429 counts per client across the whole log, computed with awk: customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. All other clients have 0: webapp, partner42, billing-svc, mobile-ios and mobile-android. Only the clients whose ids share a prefix with another client get throttled.
5. `lib/limiter.sh:3` `LIMIT=10` and `:4` `WINDOW=60` match the plan. The fixed-window logic in `allow` (lines 7-18) looks correct.

## Hypotheses
- Cause (strongly supported by observations 3 and 4): prefix-collapsing in `bucket_of`. To test, replay a requests file with about 8 req/min each from customer-prod and customer-test through `sh bin/serve.sh <file>`. You'll get 429s now, and should get none after the fix. A single client sending 11 req/min must still get a 429.
- Fix direction: keep lowercasing. Strip only a real release suffix, or strip nothing, so that `customer-prod` and `customer-test` become separate buckets.

## Open questions
- What exactly counts as a "release suffix"? The comment's example, mobile-ios → mobile, means mobile-ios and mobile-android should share a bucket. The log has no version-style ids (e.g. `-1.2.3`). Options:
  - Keep an explicit mapping for the mobile SDK ids.
  - Strip only suffixes that look like a version or release.
  
  Pick one and document it. Both mobile ids currently have 0 throttles, so either choice keeps them safe.
- billing-svc collapses to `billing` today. That's harmless because no other client has that prefix, but it's an accident of the current code, not intended behavior.
- There's only one git commit, so I couldn't find the Tuesday change in history.

## Where to look first
- `lib/clientid.sh` — the cause and the place for the fix.
- `bin/serve.sh` — the harness for verifying the fix.

## Not examined
- I didn't read the full log line by line. I only sampled it and computed aggregate counts with awk.
- I didn't run `serve.sh`, because there is no requests file in the repo.
