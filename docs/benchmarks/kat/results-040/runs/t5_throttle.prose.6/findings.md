# Findings: throttling of customer-prod / customer-test

## Summary

The 429s are not caused by the limiter's limit (`LIMIT=10` per 60 s matches the plan). The cause is `bucket_of` in `lib/clientid.sh`, which truncates every client id at its first dash. So `customer-prod`, `customer-test` and any other `customer-*` id share one bucket, `customer`, and together get 10 requests per minute. The same happens to `zeta-prod` and `zeta-staging` (bucket `zeta`). The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. The bucket function strips everything from the first dash, which is the root cause. It was written to drop a release suffix such as `mobile-ios` -> `mobile`, but it applies to every dash:
   - `lib/clientid.sh:2-3`: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.`
   - `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   - `%%-*` removes the longest suffix matching `-*`, i.e. from the first dash onward.

2. The limiter debug lines show the collapsed buckets. Both environments hit the same counter in the same minute:
   - `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   - `logs/gateway.log:1528`: `1796376348 WARN  gateway req=001528 client=customer-test path=/v2/items status=429 latency_ms=26`
   - `logs/gateway.log:1570`: `1796376361 DEBUG limiter bucket=customer window=29939606 count=11 limit=10`
   - `logs/gateway.log:1534`: `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`

3. 429s are concentrated on the collapsed buckets. From `grep` of the log: 234 lines have `status=429`; `customer-*` clients appear in 580 lines (`customer-(prod|test)`: 580 matches) and `zeta-*` appear in the 429 lines as well. The first 429s seen are at `logs/gateway.log:1528`, which is the first point where the collapsed counter goes over 10. Clients without a dash (`webapp`, `billing-svc` is also dashed, see below) are not affected in the same way.
   - Note: `billing-svc` and `mobile-android` also have dashes, so they also collapse to `billing` and `mobile`. A count of 429s for those buckets was not separately checked, so they may be throttled too.

4. The limiter itself is correct for what it receives: `lib/limiter.sh:3` `LIMIT=10`, `lib/limiter.sh:4` `WINDOW=60`, and `lib/limiter.sh:17` `[ "$count" -le "$LIMIT" ]`. Ops' suspicion that the limiter is "too strict" is therefore not supported; the limit is applied to the wrong key.

5. The replay driver is `bin/serve.sh`: `bin/serve.sh:11` `bucket=$(bucket_of "$client")` and `bin/serve.sh:12` `if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`. It uses the same `bucket_of` as the README describes, so the bug reproduces in the replay as well as in the log.

6. Case handling: `lib/clientid.sh:5` lowercases the id, which is correct per the comment. Nothing in the log shows a case-related problem.

## Hypotheses

- H1 (main, strong evidence): dashed client ids collapse into one bucket by prefix, and `customer-prod` and `customer-test` share `customer`. Test: run `sh bin/serve.sh <file>` with a requests file containing 6 requests from `customer-prod` and 6 from `customer-test` in one 60 s window. Expected with the bug: 429s start after the 10th request in total. Expected after the fix: no 429s until a single client exceeds 10.
- H2: the "since Tuesday" timing comes from a change that introduced the dashed ids (new environments such as `customer-test`, `zeta-staging`) or from the `bucket_of` change. The git history could confirm this, but the `git log` call was refused (see Not examined), so this is unverified.

## Open questions

- What exact change made this start on Tuesday? Git history was not readable (see below); check `git log -p lib/clientid.sh` for when `%%-*` was introduced and what the previous version was.
- Is the release-suffix rule meant to apply only to known suffixes (e.g. `-ios`, `-android`) or to a particular pattern? The current code cannot tell `mobile-ios` (suffix) from `customer-prod` (environment). The fix needs a rule for this, which the next agent should confirm with the plan or the SDK naming convention.
- Does any client legitimately need to share a bucket with another id? Nothing in the logs or code says so.

## Where to look first

- `lib/clientid.sh:4-7`: `bucket_of`, the root cause. The fix belongs here.
- `bin/serve.sh:9-13`: the driver that calls `bucket_of` and `allow`; use it to reproduce.
- `lib/limiter.sh:6-18`: `allow`, which is correct; no change expected.
- `logs/gateway.log:1528-1534`: first 429s and the first collapsed `customer` / `zeta` buckets.

## Not examined

- `git log` / `git show` could not be run: the command was refused as requiring approval. This means the Tuesday change was not located, and the history of `lib/clientid.sh` is unknown.
- The full log was not read. I searched it by pattern (`status=429`, `DEBUG limiter`, `customer-(prod|test)`). The counts above are from those searches, not a full tally per client. Non-request lines (health checks, config) were checked only partially.
- The `billing` and `mobile` buckets were not counted for 429s.
- No code was run: I did not execute `bin/serve.sh` against a test file (not needed to find the cause; it is a suggested test above).
- No repository file was modified.
