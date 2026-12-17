# Findings

## Summary
The 429s are not caused by the limiter's LIMIT being too strict. `lib/clientid.sh` maps distinct client ids onto one shared bucket by stripping everything after the first dash, so `customer-prod` and `customer-test` (and `zeta-prod` and `zeta-staging`) share a single 10-per-minute budget. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations
1. **Root cause: bucket collapses environments.** `lib/clientid.sh:6`:
   `printf '%s' "${id%%-*}"`
   `%%-*` removes the longest suffix starting at the first `-`, so `customer-prod` -> `customer`, `customer-test` -> `customer`. The comment at `lib/clientid.sh:2` says the intent was to fold SDK release suffixes (`"mobile-ios" -> "mobile"`), which is a different thing from environment names.
2. **Log confirms the collapse.** `logs/gateway.log` contains 232 `status=429` lines, and every one is for a `customer-*` or `zeta-*` client. Examples:
   - `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1539`: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   - `logs/gateway.log:1533`: `1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`
   - `logs/gateway.log:1564`: `1796376358 WARN  gateway req=001540 client=zeta-prod path=/v2/items status=429 latency_ms=118`
   Clients `webapp`, `billing-svc`, and `mobile-android` have no 429s in the log. They use no dash, or their bucket is not shared with another id.
3. **Limiter itself looks correct for a fixed 60 s window.** `lib/limiter.sh:3-4`: `LIMIT=10`, `WINDOW=60`. `lib/limiter.sh:9`: `win=$(( $3 / WINDOW ))`. `lib/limiter.sh:13`: `[ "$w" = "$win" ] && count=$c`. `lib/limiter.sh:17`: `[ "$count" -le "$LIMIT" ]`. Matches the plan of 10 per client per minute once buckets are per client. Lowering or raising LIMIT is not the fix.
4. **Replay wiring.** `bin/serve.sh:11-12` computes `bucket=$(bucket_of "$client")` and passes it to `allow`. So the bucket function is the only place client id becomes a bucket name.
5. **Case folding is intended.** `lib/clientid.sh:5`: `id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`. Keep it, since the header comment says ids are case-insensitive.
6. **README agrees with the design.** `README.md:7`: "`lib/clientid.sh`: turns the client id a request carries into the limiter's bucket name." It does not say the suffix is stripped, so the strip rule is the undocumented change.

## Hypotheses
- **H1 (main):** Fix `bucket_of` so that only a release suffix is removed, not an environment suffix. Test: with the fix, `customer-prod` and `customer-test` get separate buckets, and a replay of the same log shows 429s only where a single client exceeds 10 per minute.
  - Open detail: how to tell a release suffix from an environment suffix. Options: strip only a known release-suffix list (for example `-ios`, `-android`, `-web`), or only strip when the suffix is not `prod`/`test`/`staging`. The second option is fragile. The first matches the stated intent better. Check the SDK naming for `mobile-ios` vs `customer-prod` before choosing.
- **H2 (less likely):** The limiter should use a sliding window. Not supported by the data: all the 429s are consistent with a shared bucket, and the plan limit is per client per minute.

## Open questions
- Which suffixes are release suffixes (SDK versions) and which are environments? The log only shows `customer-prod`, `customer-test`, `zeta-prod`, `zeta-staging`, `mobile-android`, `mobile-ios`(not confirmed in log; only `mobile-android` appears). I did not find an authoritative list in the repo.
- Are there client ids in the log with a release suffix that the fix must still fold (for example `mobile-ios` vs `mobile-android`)? Grep for `client=mobile-` to confirm before changing the rule.
- The "since Tuesday" timing is not verified: the log is from one morning and there is no git history beyond one commit (`3a23539 task t5_throttle`), so I could not diff a prior version of `lib/clientid.sh`.

## Where to look first
- `lib/clientid.sh:4-7`: the `bucket_of` function and its `%%-*` strip. This is the bug.
- `lib/clientid.sh:1-3`: the comment, which describes the intended rule.
- `logs/gateway.log` (grep `status=429`): evidence that the collapse causes the throttling.
- `lib/limiter.sh`: confirm it needs no change.

## Not examined
- I did not run `bin/serve.sh` against a replay file, because the task says to investigate only and I did not want to create files outside `findings.md`. A replay of the log's requests through the current code would confirm the bucket collapse, and a replay after the fix would confirm the result.
- I did not look for other callers of `bucket_of` or `allow`; the repo has only `bin/serve.sh` as a caller in the file list.
- I did not analyse latency or upstream health lines in the log (`health ok`, `upstreams=4`), since they do not bear on 429s.
