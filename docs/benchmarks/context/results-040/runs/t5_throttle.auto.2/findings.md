# Findings

**Summary:** The limiter is fine (10/min fixed window). The bug is in how client ids are turned into bucket names: `bucket_of` cuts everything after the first dash, so different clients that share a prefix (customer-prod + customer-test, zeta-prod + zeta-staging) share one bucket of 10/min. The fix belongs in `lib/clientid.sh`. Leave `LIMIT` alone.

## Observations
1. `lib/clientid.sh:6` `  printf '%s' "${id%%-*}"` removes the longest `-*` suffix, so `customer-prod` and `customer-test` both become `customer`, and `zeta-prod` and `zeta-staging` both become `zeta`.
2. `lib/clientid.sh:2-3` say the intent is to strip an SDK "release suffix" (`# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.`). The rule is too broad: it treats every dash as the start of a release suffix.
3. `lib/limiter.sh:3` `LIMIT=10` matches the plan. `allow` (lines 7-18) is a correct per-bucket fixed window.
4. In logs/gateway.log, all 232 lines with status=429 come from just four clients: zeta-prod 57, customer-prod 67, zeta-staging 63, customer-test 45. These are exactly the pairs that get merged. Total request counts per client (whole log): customer-prod 316, customer-test 264, zeta-prod 302, zeta-staging 302, billing-svc 318, mobile-android 291, mobile-ios 270, webapp 269, partner42 268. Clients without a dash (billing-svc keeps its own `billing` bucket) get no 429s.
5. mobile-ios and mobile-android also merge into `mobile` but get no 429s in the log. Either their combined rate stays under 10/min, or production handles them differently. Not checked per minute.

## Hypotheses
- Cause: the prefix truncation at clientid.sh:6, probably introduced on Tuesday (git history has only one commit, so this can't be confirmed there). To test: build a requests file from the log (`awk '/req=/{sub("client=","",$5); print $1, $5}' logs/gateway.log`) and run `sh bin/serve.sh` on it before and after the fix. After the fix, a client should only get a 429 when its own per-minute count is over 10.
- Fix: keep the lowercasing, but only strip a real release/version suffix (for example a trailing `-<digits/semver>` such as `-1.4.2` or `-v3`), or don't strip anything at all. Environment names (`-prod`, `-test`, `-staging`) and platform names must stay distinct.

## Open questions
- What exactly does an "SDK release suffix" look like? The example in the comment ("mobile-ios" -> "mobile") is itself doubtful, because ios and android look like separate clients. Ask, or default to stripping only version-like suffixes.
- Whether logged ids ever include version suffixes. None appear among the 9 distinct ids in the log.

## Where to look first
- `lib/clientid.sh`: the bug and the fix.
- `bin/serve.sh`: harness for replaying requests to verify the fix.

## Not examined
- Per-minute breakdown of the 429s for each merged pair (not needed to find the cause).
- There is no repro.sh or test suite in the repo.
