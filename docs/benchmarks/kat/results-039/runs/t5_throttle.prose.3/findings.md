# Findings: 429s for customer-prod / customer-test

## Summary

The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so `customer-prod` and `customer-test` both map to the bucket `customer`, and they share one 10-requests-per-60s budget. The same bug merges `zeta-prod` and `zeta-staging` into `zeta`, which explains why zeta clients are also throttled. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`; `LIMIT=10` and `WINDOW=60` should stay as they are.

## Observations

1. **Root cause: bucket name drops the environment.** `lib/clientid.sh:6`:
   `  printf '%s' "${id%%-*}"`
   `${id%%-*}` removes the longest suffix starting at the first `-`, so `customer-prod` becomes `customer` and `customer-test` becomes `customer`. The comment at `lib/clientid.sh:2-3` says the intent is only to drop an SDK "release suffix" (its example is `"mobile-ios" -> "mobile"`), not to merge distinct clients.

2. **The gateway log confirms the merged bucket.** The DEBUG lines use the stripped name, and no `bucket=customer-*` or `bucket=zeta-*` line exists:
   - `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   - `logs/gateway.log:1540`: `1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10` (this line follows a `client=customer-prod` 429 at 1539)
   - `logs/gateway.log:1534`: `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10` (zeta-staging, the same window)
   Both environments hit `count=N > 10` within the same window (`29939605`), which is the shared-bucket signature.

3. **Customer traffic is interleaved across both environments in one window.** The first requests from both are close together:
   - `logs/gateway.log:4`: `1796374802 INFO  gateway req=000002 client=customer-prod path=/v2/items status=200 latency_ms=36`
   - `logs/gateway.log:14`: `1796374814 INFO  gateway req=000012 client=customer-test path=/v2/items status=200 latency_ms=36`
   Each environment alone is probably under 10/min, but the combined `customer` bucket is not. The log has `client=customer-(prod|test)` on 580 lines (all statuses). I did not count per-environment rates per minute, so "each env alone is under plan" is a hypothesis, not confirmed.

4. **The limiter code is correct for a fixed 10/min window.** `lib/limiter.sh:3`: `LIMIT=10`; `lib/limiter.sh:4`: `WINDOW=60`; `lib/limiter.sh:9`: `  win=$(( $3 / WINDOW ))`; `lib/limiter.sh:17`: `  [ "$count" -le "$LIMIT" ]`. The window math matches the log (`1796376330 / 60 = 29939605`). Nothing here loosens or tightens anything.

5. **Replay path uses the bucket function.** `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`, followed by `allow "$state" "$bucket" "$ts"` at line 12. So the fix in `bucket_of` flows through to `serve.sh` without changes there.

6. **Collateral damage: zeta clients.** `logs/gateway.log:1533`: `1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`; `logs/gateway.log:1564`: `1796376358 WARN  gateway req=001540 client=zeta-prod path=/v2/items status=429 latency_ms=118`. The same mechanism applies. Overall the log has 232 `status=429` lines, and these are the zeta and customer lines I checked; I did not tally the 429s per client family.

7. **Clients that will be affected by any change to the suffix rule.** Client ids in the log include `mobile-ios` (`logs/gateway.log:22`), `mobile-android` (`logs/gateway.log:9`), `zeta-prod`, `zeta-staging`, `customer-prod`, `customer-test`, `billing-svc`, `partner42`, and `webapp`. `mobile-ios` and `mobile-android` currently share the bucket `mobile`. No id in the log has a numeric or version-like suffix (a regex search for `-[0-9]` found no matches).

## Hypotheses

- **H1 (main):** `bucket_of` should keep the environment part, so that `customer-prod` and `customer-test` get separate buckets, each with the plan's 10/min. Test: after the change, the DEBUG lines should show `bucket=customer-prod` and `bucket=customer-test`, and 429s for these clients should drop to what a per-client 10/min limit would give. Running `sh bin/serve.sh <file>` on a requests file built from `logs/gateway.log` (lines `<ts> <client>`) would show it, but I did not run this (see Not examined).
- **H2:** The release-suffix stripping is meant only for a version-like tail (for example `-2.3.1`, `-v2`), or for a known SDK-platform list. The first option would keep `customer-prod` and `zeta-staging` intact, but would also keep `mobile-ios` and `mobile-android` separate, which may not match the intent. This needs a decision from whoever owns the SDK naming convention.
- **H3:** The regression is recent, since the `bucket_of` logic was likely added or changed on Tuesday. This is not confirmed: the git history has one commit (`9fe1a4a task t5_throttle`), so it does not show when the logic changed.

## Open questions

- What does a "release suffix" look like in practice? The comment gives only `mobile-ios`, which is a platform, not a release. Is the intent to strip platforms, versions, or both?
- Should `mobile-ios` and `mobile-android` be one client (`mobile`) or two? Right now they are one bucket.
- Does the real gateway (not the `bin/serve.sh` replay) use `lib/clientid.sh`? The log's DEBUG bucket names are consistent with `bucket_of`, but I did not check for any other code path, and the repo contains only these scripts.
- Why "since Tuesday"? The log only covers this morning and does not show a deploy or config change; no `deploy`/`config`/`reload` lines appear in it.

## Where to look first

- `lib/clientid.sh:4-7`: the `bucket_of` function and its suffix rule. This is where the fix belongs.
- `lib/clientid.sh:2-3`: the comment that states the intended rule.
- `lib/limiter.sh:3-4`: `LIMIT` and `WINDOW`. The plan is 10 per client per minute; do not change these to fix the bug.
- `logs/gateway.log:1528-1540`: a clear example of the merged bucket, with the DEBUG line naming `bucket=customer`.
- `bin/serve.sh:9-13`: the replay loop, useful for testing the fix against a requests file.

## Not examined

- **Per-environment request rates.** I did not compute how many requests each of `customer-prod` and `customer-test` sent per minute, so I cannot confirm each one alone is within 10/min. A tally by client and minute from the log would settle it.
- **Full 429 tally.** I counted the total (232 `status=429` lines) and sampled zeta and customer lines, but did not break the 429s down by client.
- **Running the replay.** I did not run `bin/serve.sh` on the log. Building a requests file from the log needs a pipeline or redirect, which the allowed command list does not cover, so I did not try it. Testing the fix is left to the next agent.
- **Git history.** The repo has a single commit, so there is no diff showing when `bucket_of` changed.
- **Log lines outside request, health and limiter debug.** I searched for deploy/config/reload/ERROR lines and found none; I did not read the whole 262 KB log.
