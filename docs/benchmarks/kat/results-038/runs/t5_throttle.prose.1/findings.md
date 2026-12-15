# Findings: throttling of customer-prod / customer-test

## Summary
The limiter is not too strict; the bucket key is wrong. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so `customer-prod` and `customer-test` both map to the bucket `customer` and share one 10-per-minute quota. The same collapse hits `zeta-prod` and `zeta-staging` (bucket `zeta`). The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations (most important first)

1. **Root cause: bucket key drops the environment suffix.**
   `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   `%%-*` removes the longest suffix starting at the first `-`, so `customer-prod` becomes `customer`. The comment on lines 1-3 says this is meant for SDK release suffixes (`mobile-ios` -> `mobile`), but it also merges distinct environments.

2. **Log confirms both environments draw from one bucket.** `logs/gateway.log`, DEBUG lines show `bucket=customer` for requests from both clients:
   `logs/gateway.log:1529: 1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   `logs/gateway.log:1540: 1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10`
   `logs/gateway.log:1548: 1796376347 DEBUG limiter bucket=customer window=29939605 count=11 limit=10`
   Lines 1528 and 1539 show the 429s for `client=customer-test` and `client=customer-prod` respectively, both in the same window (`29939605`). Counts keep climbing past 10 because the shared counter is incremented by both environments.

3. **Same pattern for zeta.** `logs/gateway.log:1534: 1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`. `zeta-prod` and `zeta-staging` share `bucket=zeta`.

4. **Scale.** `grep` for `client=customer-(prod|test)` with `status=429` returns 112 lines in `logs/gateway.log`. Total `status=429` lines are many more; I did not count them all.

5. **Limiter is correct per spec.** `lib/limiter.sh:3-4` sets `LIMIT=10` and `WINDOW=60`, matching the plan. `lib/limiter.sh:13-17` implements a fixed window with a per-bucket counter; nothing there is looser or stricter than 10/min. Changing `LIMIT` would violate the plan.

6. **Replay harness.** `bin/serve.sh:9-12` reads `<ts> <client>` lines, calls `bucket_of`, then `allow`. It is the test driver; the bug is reproduced through it, so `sh bin/serve.sh <requests-file>` against a file with customer-prod and customer-test lines should show the collapse.

## Hypotheses
- **H1 (main):** Replacing `${id%%-*}` so that only the SDK release suffix is removed (for example, strip a trailing `-<version-like>` or a known SDK suffix list, and keep environment names intact) gives `customer-prod` and `customer-test` separate buckets while preserving `mobile-ios` -> `mobile`. Test: write a small requests file with interleaved `customer-prod` / `customer-test` lines and an `mobile-ios` / `mobile-android` pair, run `sh bin/serve.sh`, and check that 10 pass per environment.
- **H2 (less likely):** The "since Tuesday" start date suggests a recent change to `lib/clientid.sh`. I could not confirm this (see below).

## Open questions
- **What changed on Tuesday?** I could not run `git log` (the command required approval), so I don't know which commit introduced the `%%-*` logic. Check `git log -p -- lib/clientid.sh` to see whether the suffix stripping is new. If it is new, it confirms the cause; if it is old, something else may have changed the client id format (for example, SDKs now sending `customer-prod` where they used to send `customer`).
- **Which ids are real environments vs SDK suffixes?** The fix needs a rule to tell them apart. The log has `mobile-android`, `mobile-ios`(?), `zeta-prod`, `zeta-staging`, `customer-prod`, `customer-test`, `billing-svc`, `webapp`. I did not enumerate all client ids in the log.
- **Does the customer's plan apply per client id or per account?** The plan says "10 requests per client per minute"; if each environment is its own client, separate buckets are correct. Confirm with the spec owner.

## Where to look first
1. `lib/clientid.sh:4-7`: the `bucket_of` function; the bug is on line 6.
2. `logs/gateway.log` lines 1528-1551: DEBUG `limiter bucket=customer` entries show the shared counter.
3. `bin/serve.sh:11`: calls `bucket_of`; no change needed here.
4. `lib/limiter.sh`: correct; do not change `LIMIT` or `WINDOW`.

## Not examined
- **Full git history:** `git log` was refused, so I have no commit-level view of when `clientid.sh` changed.
- **Full log:** I searched for customer/zeta/429/limiter lines and read the first 15 lines. I did not scan the full 262 KB file for other affected clients or for the exact start of the incident.
- **Tests:** none exist in the repo (the Glob showed none), and I did not run `bin/serve.sh`; the conclusion is from reading the code and log, not from a reproduction.
