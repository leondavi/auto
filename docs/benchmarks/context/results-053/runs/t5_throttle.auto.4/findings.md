# Findings

**Summary:** The limiter is not too strict. The client-id normalization strips everything after the first dash, so separate clients such as `customer-prod` and `customer-test` (and `zeta-prod` and `zeta-staging`) end up in one shared bucket and split a single limit of 10 per minute. The fix belongs in `lib/clientid.sh`. Leave `LIMIT=10` as it is.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`. `%%-*` removes everything from the first `-` onward, so `customer-prod` and `customer-test` both become `customer`, and `zeta-prod` and `zeta-staging` both become `zeta`.
2. `lib/clientid.sh:2-3`: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` This is the intent behind the stripping, but it also merges real environment ids.
3. Counting 429s in logs/gateway.log with awk gives: `customer-prod 67`, `customer-test 45`, `zeta-prod 57`, `zeta-staging 63`. No other client was throttled. Both affected customers have two dashed environment ids. `webapp`, `billing-svc` and `mobile-android` have no 429s.
4. `lib/limiter.sh:3`: `LIMIT=10`. This matches the plan. The fixed-window logic (lines 7-18) looks correct for one bucket per client.
5. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`. This is the only place the bucket is computed.

## Hypotheses
- Cause (very likely): merging buckets on the first dash. To test, replay a single client's requests: each environment should stay at or under 10 per minute on its own and only go over when combined. You can replay with `sh bin/serve.sh <file of "ts client" lines>`; awk can build that file from the log.
- Fix: keep only lowercasing. If release suffixes really need stripping, strip only a real release/version suffix (for example a numeric or semver tail like `-1.2.3`), never an environment name like `-prod`, `-test` or `-staging`. Check that `mobile-android` and `mobile-ios` are handled as the README or product intends.

## Open questions
- What do SDK "release suffixes" actually look like? The only example (`mobile-ios`) is arguably a platform, not a release. Check README.md.
- What changed on Tuesday? Git history has only one commit, so I could not tell.

## Where to look first
- `lib/clientid.sh` holds the bug.
- `README.md` may define the client-id rules; I did not read it.

## Not examined
- README.md, and the log beyond the per-client 429 counts. No repro script exists in the repo.
