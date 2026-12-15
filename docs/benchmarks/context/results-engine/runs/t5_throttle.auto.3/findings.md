# Findings: excess HTTP 429s

**Summary:** The limiter itself (LIMIT=10, 60 s fixed window) is correct. The bug is in how client IDs become bucket names: `bucket_of` cuts off everything after the first dash, so different clients share one bucket (`customer-prod` and `customer-test` both become `customer`, and `zeta-prod` and `zeta-staging` both become `zeta`). Fix it in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`. This removes the first dash and everything after it, so `customer-prod` and `customer-test` both give `customer`.
2. `lib/clientid.sh:1-3` — the comment says the intent is only to drop an SDK *release suffix*: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The code treats any part after a dash as a suffix, including environment names like prod and test.
3. The log shows the merged buckets directly, e.g. `logs/gateway.log` DEBUG lines: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10` and `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`. The only buckets in the DEBUG lines are `customer` and `zeta`. (To list them: `awk '/DEBUG limiter/' logs/gateway.log`.)
4. Per-client 429 counts in the log: customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. No other client got any 429. Client IDs seen: webapp, billing-svc, partner42, mobile-ios, mobile-android, customer-prod, customer-test, zeta-prod, zeta-staging.
5. `lib/limiter.sh:3` `LIMIT=10` and `lib/limiter.sh:4` `WINDOW=60` match the plan. `allow()` (lines 7-18) counts correctly per bucket and window. Leave it as it is.
6. `bin/serve.sh:11` `  bucket=$(bucket_of "$client")` is the only caller.

## Hypotheses
- Cause (strongly supported by the code and the DEBUG lines): the Tuesday change stripped the suffix after the first dash for every client, so separate clients that share a prefix now share one quota of 10 per minute. To test: build an input file in which customer-prod and customer-test each send 6 requests in the same minute, and run `sh bin/serve.sh file`. Today it should return 2× `429`; after the fix it should return none.
- Some clients really do exceed 10 per minute on their own, which is correct to throttle. Counting by the full client ID in the log gives over 10 in some minutes for customer-prod (e.g. 14 in window 29939590) and customer-test (16 in 29939606). Do not expect zero 429s after the fix.

## Open questions
- What exactly counts as a "release suffix"? The comment's own example ("mobile-ios" -> "mobile") would merge mobile-ios and mobile-android into one bucket. That is the same bug, unless those two really are one client. Yet the log shows no 429s for mobile-* or billing-svc (`billing-svc` would become `billing`, which is harmless because nothing else maps to it). The log may come from a slightly different build, or mobile may be treated as one client on purpose. Safest fix: lowercase the ID and keep it whole. Only strip a suffix that looks like a version (e.g. `-v1.2.3`, `-1.4`, i.e. a dash followed by an optional `v` and digits/dots). Never strip env words like prod, test or staging.
- There's no git history before the single commit `5d954a9`, so I couldn't confirm what changed on Tuesday.

## Where to look first
- `lib/clientid.sh` — the fix goes here (line 6, and update the comment on lines 1-3).
- `bin/serve.sh` — use it to replay test input (`<unix-seconds> <client-id>` per line).

## Not examined
- I didn't replay `logs/gateway.log` through `bin/serve.sh`. Its line format (`ts LEVEL gateway req=… client=…`) doesn't match the replayer's input, so it would need converting first, e.g. `awk 'match($0,/client=[^ ]+/){print $1, substr($0,RSTART+7,RLENGTH-7)}' logs/gateway.log` into a file inside the work dir.
- I didn't run any tests, and there are none in the repo.
