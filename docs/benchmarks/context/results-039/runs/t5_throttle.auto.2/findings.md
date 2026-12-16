# Findings: t5_throttle

**Summary:** The limiter isn't too strict. The problem is client-id normalisation. `bucket_of` cuts every id at its first dash, so separate clients that share a prefix (customer-prod/customer-test, zeta-prod/zeta-staging, mobile-ios/mobile-android) share one 10/min bucket. The fix belongs in `lib/clientid.sh`. Leave `LIMIT=10` in `lib/limiter.sh` unchanged.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`. `%%-*` deletes everything from the **first** dash, so `customer-prod` and `customer-test` both become `customer`.
2. `lib/clientid.sh:2-3` — `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The intent was to drop a *release/version* suffix. The example is misleading: `-ios` is a platform, not a release. Every client id in the log uses a dash for an environment or platform name (`-prod`, `-test`, `-staging`, `-ios`, `-android`, `-svc`). None looks like a version.
3. `lib/limiter.sh:3` — `LIMIT=10`. This matches the plan, and the fixed-window logic at lines 7-18 looks correct. Don't change it.
4. 429 counts in logs/gateway.log, from awk over `client=`/`status=` fields. Only dashed ids that share a prefix with another client get 429s: customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. webapp, partner42, billing-svc, mobile-ios and mobile-android have 0. Example lines: `logs/gateway.log:4` `1796374802 INFO  gateway req=000002 client=customer-prod path=/v2/items status=200 latency_ms=36`. The first line is `1796374801 INFO  gateway req=000000 client=zeta-staging path=/v2/orders status=200 latency_ms=126`.
5. Peak requests per 60 s window, merged by first-dash prefix: customer 20, zeta 21, mobile 19. Each customer env on its own is 14 or 16.

## Hypotheses
- Main cause (strongly supported): bucket collapsing in `bucket_of`. Fix: lowercase the id and keep the whole id. If you still want to strip a release suffix, strip only a version-like trailing segment (e.g. `-v1.2`, `-1.4.0`). Never strip an environment or platform name. Test: replay `<ts> <client>` lines through `sh bin/serve.sh file`. Check that customer-prod and customer-test (each ≤10/min) both get 200s, that one id with 11 requests in a minute still gets a 429, and that `Customer-Prod` and `customer-prod` share a bucket.
- To build a replay file: `awk '{for(i=1;i<=NF;i++)if($i~/^client=/)print $1, substr($i,8)}' logs/gateway.log > reqs.txt`. You must write it inside the repo, because /tmp is refused.

## Open questions
- Even single clients exceed 10 in some 60 s windows (partner42 peaks at 16, webapp at 12), yet the log shows no 429s for them. mobile-ios + mobile-android peak at 19 combined with no 429s either. So the production gateway's statuses don't exactly match a replay through this code: different window alignment, retries, or a deploy time ("since Tuesday"). Don't treat the log statuses as an exact oracle. I did not resolve this.
- Is there a real "release suffix" format some SDKs send? None appears in the log. Git history has only one commit, so I can't tell what changed on Tuesday.

## Where to look first
- `lib/clientid.sh` — the bug and the fix.
- `bin/serve.sh` — the harness for testing (reads `<ts> <client>` per line).

## Not examined
- I didn't run `bin/serve.sh` against the log. I only did the aggregate awk analysis above.
