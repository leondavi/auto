# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` cuts a client id at the first dash, so distinct clients that share a prefix (customer-prod and customer-test, zeta-prod and zeta-staging) land in one bucket and share one 10/min budget. The fix belongs in `lib/clientid.sh`. `LIMIT=10` should stay as it is.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   `%%-*` removes everything from the FIRST dash. `customer-prod` and `customer-test` both become `customer`. `zeta-prod` and `zeta-staging` both become `zeta`.
2. `lib/clientid.sh:1-3`: the comment says `some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client.`
   This is the intent that produced the over-broad stripping. It treats any dash suffix as a release suffix. Nothing in the repo or log shows what a release suffix looks like, e.g. a version number. `-prod`, `-test`, `-staging` are environments, and the log gives no sign they are release suffixes.
3. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`
   The bucket is only the output of `bucket_of`, and `bin/serve.sh:12` passes it to `allow`.
4. `lib/limiter.sh:3,17`: `LIMIT=10` and `  [ "$count" -le "$LIMIT" ]`
   This is a fixed window of 60 s, keyed per bucket. It looks correct. The comment at `lib/limiter.sh:2` reads `# The plan says 10 per client per minute. (Ops asked whether 10 is too strict.)`.
5. `logs/gateway.log`: every 429 is for one of four clients: customer-prod (67), customer-test (45), zeta-prod (57) and zeta-staging (63). They are the clients whose ids share a prefix with a sibling in the log. A first example is at line 1528: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`.
   Other clients such as webapp, billing-svc, partner42, mobile-android and mobile-ios have no 429s. I did not check why mobile-android and mobile-ios, which would also merge into `mobile`, are not throttled. They may simply be under the combined rate.
   I counted with `awk` over field 5 on lines containing `status=429`. Grep for `status=429` to see them.
6. The log is 2859 lines, and the first 429 is at line 1528. The log has no per-bucket information, so the bucketing is inferred from the code.

## Hypotheses
- Cause (high confidence from the code): the shared `customer` bucket means customer-prod and customer-test together exceed 10 requests per window. Both then get 429 at the same moment, which matches the report.
- To test: build a requests file with 6 requests from `customer-prod` and 6 from `customer-test` in the same 60 s window. Run `sh bin/serve.sh <file>`. With the bug, the 11th and 12th get 429. After a fix, all 12 should get 200.
- Also test that a client over 10 on its own id still gets 429 on the 11th request, so the limiter does not get looser than the plan.
- "Since Tuesday" suggests `lib/clientid.sh` changed then, or that these clients started sending dash-style ids. The repo has a single commit, so there is no history to confirm which.

## Open questions
- What release suffixes do real SDKs send? Examples would be `mobile-ios-2.3` or `-v2`. The fix has to collapse those without merging environment names. The data to settle this is not in the repo.
- Is a prefix such as `mobile` supposed to be one client for ios and android? The comment suggests so, but that may be the same bug.
- Does case-folding (`tr 'A-Z' 'a-z'`) need to stay? The comment says ids are case-insensitive, so keep it.

## Where to look first
1. `lib/clientid.sh`: the fix goes here. Strip only a recognised release suffix, or only a trailing version-like part, instead of everything after the first dash. Keep the lowercasing.
2. `bin/serve.sh` and `lib/limiter.sh`: use these to verify. Do not change `LIMIT` or `WINDOW`.
3. `logs/gateway.log`: use the distinct client ids to decide what suffix rule is safe.

## Not examined
- I did not run `bin/serve.sh` against the log or a repro, so the bucketing is not reproduced. I read the code and counted the log.
- I did not work out exact per-window request counts per client. Only the 429 counts per client were checked.
- I did not look at fixed-window edge effects at window boundaries, because they do not explain the cross-client cutoff.
