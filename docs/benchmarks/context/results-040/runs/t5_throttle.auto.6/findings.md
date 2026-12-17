# Findings: excess HTTP 429s

**Summary:** The limiter itself (10/60 s fixed window) is fine. The cause is in the bucket key: `bucket_of` cuts the client id at the *first* dash, so separate clients like `customer-prod` and `customer-test` (and `zeta-prod`/`zeta-staging`) share one bucket and one limit of 10. Fix belongs in `lib/clientid.sh`, not `lib/limiter.sh`.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` removes everything from the first `-`. Comment at `lib/clientid.sh:2-3`: "some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client." That intent (merge SDK variants) is applied to **every** dashed id, so `customer-prod` and `customer-test` both become `customer`.
2. Every 429 in `logs/gateway.log` belongs to a dashed environment client (counted with awk on `status=429`): customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. No other client gets any 429. This matches the report that both customer environments were cut off together.
3. `lib/limiter.sh:3` — `LIMIT=10` and `lib/limiter.sh:4` — `WINDOW=60` match the plan. The logic at `lib/limiter.sh:7-18` looks correct for a fixed window. Don't loosen it.
4. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")` is the only place that calls the bucket function. serve.sh replays a file of `<ts> <client>` lines.

## Hypotheses
- The fix is to stop collapsing unrelated ids. Lowercasing should stay. Only a real SDK/release suffix should be stripped. Which suffixes count is not specified anywhere: the comment's only example is `mobile-ios`, and `mobile-android` appears in the log. Two options: (a) strip only known SDK suffixes (e.g. `ios`, `android`), or (b) strip nothing except case. Test: build a requests file from the log (`awk '/req=/{split($5,a,"=");print $1, a[2]}' logs/gateway.log`) and run it through `sh bin/serve.sh <file>`. Check that customer-prod and customer-test get separate buckets, and that no client gets more than 10 requests with status 200 in any 60 s window.

## Open questions
- Per-client, per-minute counts in the log show that some non-dashed or SDK clients went over 10 requests in a minute without being logged as 429: webapp, billing-svc, partner42, mobile-ios, mobile-android. So the production gateway that wrote the log may not behave exactly like this repo's code. Alternatively, a deploy on Tuesday introduced the first-dash truncation. There is no git history to confirm this (one commit only).
- Should `mobile-ios` and `mobile-android` share a bucket ("mobile")? The comment implies yes. Keep that behavior unless told otherwise.

## Where to look first
- `lib/clientid.sh`: the bug, a 7-line file.
- `bin/serve.sh`: harness for replay testing.

## Not examined
- I did not read the README in detail. No repro.sh exists.
