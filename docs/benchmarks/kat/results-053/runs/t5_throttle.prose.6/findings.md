# Findings: 429s for customer-prod/customer-test

## Summary
The limiter is not the problem; the bucket key is. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so `customer-prod` and `customer-test` (and `zeta-prod`/`zeta-staging`) all land in one bucket (`customer`, `zeta`) that is capped at 10 per minute. The log confirms both environments hit the same bucket and the 10/min cap is applied across both. No file has been changed.

## Observations
1. **Bucket key strips the environment suffix** (most important). `lib/clientid.sh:6`:
   `  printf '%s' "${id%%-*}"`
   With `id=customer-prod` this yields `customer`; with `id=customer-test` it also yields `customer`. The comment at `lib/clientid.sh:2-3` says the intent is to fold *release* suffixes: `"mobile-ios" -> "mobile"`. The rule is too broad, since it also folds environment suffixes.

2. **Log shows the shared bucket in use.** `logs/gateway.log:1529`:
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   Both environments appear under that bucket. Example request lines:
   - `logs/gateway.log:14`: `1796374814 INFO  gateway req=000012 client=customer-test path=/v2/items status=200 latency_ms=36`
   - `logs/gateway.log:4`: `1796374802 INFO  gateway req=000002 client=customer-prod path=/v2/items status=200 latency_ms=36`
   - `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1539`: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`

3. **Other environment-suffixed clients are affected the same way.** `logs/gateway.log:1534`:
   `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`
   This covers `zeta-prod` and `zeta-staging` (e.g. `logs/gateway.log:1534` and `logs/gateway.log:1533` for `client=zeta-staging ... status=429`, `logs/gateway.log:1564` for `client=zeta-prod ... status=429`).

4. **Counts per bucket far exceed 10 at 429 time.** Examples: `logs/gateway.log:1529` customer count=13; `logs/gateway.log:1534` zeta count=19; `logs/gateway.log:1563` customer count=17. This matches two environments sharing one budget of 10.

5. **Limiter logic is a simple fixed window** (`lib/limiter.sh:3-4`, `lib/limiter.sh:7-18`): `LIMIT=10`, `WINDOW=60`, counter reset when window index changes, and `count` increments even on rejected requests (`lib/limiter.sh:15-17`). Nothing here looks wrong for a 10/min plan, so I'd keep `LIMIT=10` and `WINDOW=60` unchanged.

6. **Log format differs from the replay input format.** `bin/serve.sh:9-12` reads `<ts> <client>` lines and prints `200`/`429`. `logs/gateway.log` is a different format (`<ts> INFO gateway req=... client=... status=...`) and includes `DEBUG limiter` lines. Replaying the log directly would need a transform.

## Hypotheses
- **H1 (primary, strongly supported):** `bucket_of` folds `<client>-<env>` into `<client>`, so separate environments share one 10/min budget. Test: `sh bin/serve.sh <file>` with lines `1796376330 customer-prod` and `1796376331 customer-test` repeated ~6 times each; with the current code, the 11th request returns 429 even though each env has only 6. After fixing the key, each env should get its own 10.
- **H2 (less likely):** `bucket_of` folding case-insensitively could merge distinct ids differing only in case. Not seen in the log; not yet verified.

## Open questions
- **Are `customer-prod` and `customer-test` one client or two?** The task says "some API clients ... both of its environments", and the plan is "10 requests per client per minute". If the customer is one client across two environments, a shared bucket might be intended, and the real fix might be a different one. I could not settle this from the repo or log. Check the plan/billing source of truth, or ask ops.
- **Why "since Tuesday"?** I could not check `git log` for the change: the git command needed approval and was refused. `.git/logs/HEAD` and the single commit `4262baf task t5_throttle` are the only history visible. The change that introduced the `%%-*` rule was not identified.
- **Which suffixes are release vs environment?** The rule should probably only strip known SDK release suffixes (e.g. `-ios`, `-android`), not `-prod`, `-test`, `-staging`. I haven't seen a list.
- **Do `mobile-ios` and `mobile-android` (log lines 22, 9) need to stay merged?** They fold into `mobile`, which matches the comment's intent. Confirm this is desired.

## Where to look first
- `lib/clientid.sh:4-7` (`bucket_of`): the cause. The fix belongs here, not in `lib/limiter.sh`. Avoid changing `LIMIT`/`WINDOW`, which would loosen or tighten the plan.
- `lib/limiter.sh:3-4`: confirm the 10/min plan limit is correct; no change needed as far as I can tell.
- `bin/serve.sh:9-12`: the replay driver; use it to test the fix.
- `logs/gateway.log:1528-1600`: the 429 burst for customer and zeta, with DEBUG limiter lines.

## Not examined
- **Git history** (`git log -p`): blocked, since the command needed approval. Would show when `%%-*` was introduced and confirm the "since Tuesday" timing.
- **Full log:** I looked at the first ~25 lines, the 429 section near line 1528, and grep counts. I did not reconstruct per-client request counts across the whole 262 KB file, nor the exact morning timeline.
- **No tests exist** in the repo (only `bin/serve.sh`, `lib/*.sh`, `README.md`, the log). I did not run `bin/serve.sh`, since it needs a request file and I was not able to write one outside allowed paths.
- **Other clients** (`webapp`, `partner42`, `billing-svc`, `mobile-*`) were not checked for 429s.
