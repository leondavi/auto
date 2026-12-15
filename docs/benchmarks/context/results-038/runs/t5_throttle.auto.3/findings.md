# Findings: excess HTTP 429s

**Summary:** The limiter is not too strict. The cause is how client ids are turned into bucket names. `bucket_of` cuts off everything after the first dash, so different clients end up sharing one bucket and one 10/min quota: customer-prod and customer-test both become `customer`, and zeta-prod and zeta-staging both become `zeta`. The fix belongs in `lib/clientid.sh`. `LIMIT=10` should stay as it is.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`. This removes everything from the first `-` onward, so `customer-prod`, `customer-test` → `customer`, `zeta-prod`, `zeta-staging` → `zeta`, `mobile-ios`, `mobile-android` → `mobile`, and `billing-svc` → `billing`.
2. `lib/clientid.sh:1-3`: `# The limiter's bucket for a client id. Ids are case-insensitive, and some` / `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The stated aim is to remove an SDK *release* suffix. Environment names such as `-prod`, `-test` and `-staging` are not release suffixes, but the code removes them too.
3. `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`. Likewise `logs/gateway.log:1534`: `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`. These lines show the merged buckets going over the limit.
4. All the DEBUG limiter lines in the log have `bucket=customer` or `bucket=zeta` and nothing else (checked with awk).
5. The 429s in the log, counted per client: customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. No other client got a 429. Total requests per client are about 264–318 for every client, so the clients being throttled are not sending more than the others. They are throttled because they share a bucket.
6. `lib/limiter.sh:3`: `LIMIT=10`. The fixed 60 s window logic (`lib/limiter.sh:7-18`) looks correct. Do not change it.

## Hypotheses
- The bad suffix stripping (probably the change made on Tuesday; git history has only one commit, so this cannot be checked) merges a customer's environments into one bucket. To test it: write a requests file with 6 `customer-prod` and 6 `customer-test` requests in the same minute, then run `sh bin/serve.sh file`. The current code gives two 429s. After the fix it should give none. Also check that 11 `customer-prod` requests in one minute still give one 429, and that `Customer-Prod` and `customer-prod` share a bucket (ids are case-insensitive).
- Suggested fix: keep the lowercasing. Strip only a real release/version suffix (for example a trailing `-<digits/dots>` or `-v<digits>…`), or strip nothing at all. Every distinct client id after the dash must stay its own bucket.

## Open questions
- What does a real "release suffix" look like? The only example in the comment, "mobile-ios" -> "mobile", is a platform, not a release. Should mobile-ios and mobile-android share a bucket? They have no 429s in the log, so this has no effect on the incident, but the fix will change it. Keep them separate unless someone confirms otherwise.
- I could not confirm from git what changed on Tuesday (there is a single commit, `db02ea3`).

## Where to look first
- `lib/clientid.sh`: the bug, one line.
- `bin/serve.sh`: a harness for reproducing the problem (input is `<unix-seconds> <client-id>` per line).

## Not examined
- I did not read the log line by line (262 KB). I only aggregated it with awk and grep.
