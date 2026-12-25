# Findings

**Summary:** The limiter (LIMIT=10/60 s) is fine. The cause is the client-id → bucket mapping in `lib/clientid.sh`: it cuts off everything after the first dash, so separate clients that share a prefix (customer-prod + customer-test, zeta-prod + zeta-staging) share one bucket and use up a single 10/min allowance between them. Fix it in `bucket_of`, not in the limiter.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` — removes the first dash and everything after it, so `customer-prod` and `customer-test` both become `customer`, and `zeta-prod`/`zeta-staging` both become `zeta`. The comment says this is meant only for SDK release suffixes: `lib/clientid.sh:2-3` "some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client." (That example also merges mobile-ios with mobile-android.)
2. `lib/limiter.sh:3` — `LIMIT=10`. This is a fixed window, `win=$(( $3 / WINDOW ))` (line 9). It matches the plan. Don't change it.
3. `logs/gateway.log`: all 429s go to the dashed clients that share a prefix: customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. No other client gets any 429. (Command: awk on `status=429`, field 5.)
4. `bin/serve.sh:11-12` — `bucket=$(bucket_of "$client")` and then `allow "$state" "$bucket" "$ts"`. This is the only place a bucket is chosen.

## Hypotheses
- Fix: make `bucket_of` lowercase the id and keep the full id. If the SDK-suffix behaviour has to stay, strip only a real release/version suffix, for example a trailing `-<digits/semver>` such as `-1.2.3` or `-v2`. Never strip `-prod`, `-test` or `-staging`, and never strip a whole name segment. Test: replay with `sh bin/serve.sh <file>`. The file has lines of `ts client` (log field 1, and field 5 without the `client=` prefix). Expect the customer-prod and customer-test buckets to be counted separately, and each id still held to ≤10 per minute.

## Open questions
- Which "release suffix" forms are real? The repo has no examples. The only one given ("mobile-ios") is a platform, not a release. Check this against README.md.
- The per-id counts in the log sometimes go over 10 per minute without a 429: webapp 12, billing-svc 13, partner42 16, mobile-ios 13 in some windows (awk over `int(ts/60)`). So the production gateway may not match this repo's limiter exactly, for example a different window alignment. After the fix, some of these ids would get 429s under the repo limiter. That is correct under the plan.

## Where to look first
- `lib/clientid.sh` (the bug). `bin/serve.sh` (harness to replay requests).

## Not examined
- README.md was not read. No repro was run, because the repo has no requests file.
