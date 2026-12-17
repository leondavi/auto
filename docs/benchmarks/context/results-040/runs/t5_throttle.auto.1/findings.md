# Findings: t5_throttle (excess HTTP 429s)

**Summary:** The limiter isn't too strict. The problem is in `lib/clientid.sh`: `bucket_of` cuts off everything from the first dash, so different clients like `customer-prod`/`customer-test` and `zeta-prod`/`zeta-staging` end up in one bucket. They then share a single limit of 10/min. Fix this in `bucket_of`. Leave `LIMIT=10` as it is.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`. This removes everything from the first `-` onward, so `customer-prod` → `customer` and `customer-test` → `customer`.
2. `lib/clientid.sh:2-3`, the comment that explains why: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.`
3. The log shows the merged bucket. `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`, followed directly by `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`. The same happens for zeta at `logs/gateway.log:1534`: `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`.
4. Count of 429s per client in the log (from awk): customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. No other client gets any 429s.
5. Client ids in the log, with request counts: mobile-android 291, mobile-ios 270, partner42 268, billing-svc 318, webapp 269, zeta-prod 302, zeta-staging 302, customer-prod 316, customer-test 264. Note that `billing-svc` is also cut down, to `billing`, but nothing else shares that bucket.
6. `lib/limiter.sh:3`: `LIMIT=10`. The fixed-window logic at lines 7-18 looks correct: one count per bucket per 60 s window. It is not the cause.

## Hypotheses
- I have only partly checked this. Before the regression (Tuesday), the full lowercased id was probably the bucket, and someone later added the dash-stripping to merge SDK variants. The comment's own example is wrong: "mobile-ios" and "mobile-android" are separate entries in the log. It is unclear whether those two *should* share the `mobile` bucket. Product needs to decide. A safe fix: lowercase the full id, and strip only a known release-suffix format if one exists (for example a version string such as `-1.2.3` or `-v2`). Do not strip on any dash. To test, make a requests file in the `<unix-seconds> <client-id>` format with 10 customer-prod and 10 customer-test requests in one minute. Run `sh bin/serve.sh file` and expect all 200s. An 11th customer-prod request should get 429. Also check that `CUSTOMER-PROD` maps to the same bucket as `customer-prod`.

## Open questions
- What does an "SDK release suffix" actually look like? The repo and the log don't show any real example. No ids like `x-1.2` appear in the log.
- Should mobile-ios and mobile-android share a quota? Today they do.
- I couldn't tell from the repo what changed on Tuesday. Git history has only one commit.

## Where to look first
- `lib/clientid.sh`: this is where the fix belongs.
- `bin/serve.sh`: the replay harness for testing (`sh bin/serve.sh <file>`).

## Not examined
- I didn't replay the whole log through serve.sh (the log format differs from the input format serve.sh expects). I also didn't read the p99/INFO lines beyond what's listed above.
