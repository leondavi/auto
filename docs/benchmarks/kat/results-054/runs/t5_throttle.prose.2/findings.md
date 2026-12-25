# Findings

## Summary
The 429s are not caused by the limiter's numbers (LIMIT=10, WINDOW=60 match the plan). The cause is in `lib/clientid.sh`: `bucket_of` strips everything after the first dash, so distinct environments of one customer (`customer-prod`, `customer-test`) and of one product (`zeta-prod`, `zeta-staging`) collapse into a single bucket that shares one 10/min budget. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations (most important first)

1. **The bucket function truncates at the first dash.** `lib/clientid.sh:6`:
   `  printf '%s' "${id%%-*}"`
   `${id%%-*}` removes the longest suffix starting at the first `-`. So `customer-prod` -> `customer`, `customer-test` -> `customer`, `zeta-prod` / `zeta-staging` -> `zeta`. The comment at `lib/clientid.sh:2-3` says the suffix is a "release suffix" (e.g. `mobile-ios` -> `mobile`), which is a different thing from an environment suffix. The code cannot tell them apart.

2. **The limiter itself is per bucket, fixed 60 s window.** `lib/limiter.sh:3-4`:
   `LIMIT=10`
   `WINDOW=60`
   and `lib/limiter.sh:17`: `  [ "$count" -le "$LIMIT" ]`. The window and limit match the stated plan (10 per client per minute), so the limiter is not too strict. It is just keyed on the wrong name.

3. **Log evidence: all 429s are on the two shared-prefix families.** `logs/gateway.log` contains 232 lines with `status=429`. Every one is for a `customer-*` or `zeta-*` client. Examples:
   - `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1539`: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   - `logs/gateway.log:1564`: `1796376358 WARN  gateway req=001540 client=zeta-prod path=/v2/items status=429 latency_ms=118`
   - `logs/gateway.log:1533`: `1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`

4. **Clients with no dash are never throttled in the log.** A search for `status=429` on `client=webapp`, `client=billing-svc`, or `client=mobile-android` returned 0 matches. These have no dash, so they get their own bucket and are unaffected. This fits the bug.

5. **Both customer environments appear interleaved early in the log, before any 429.** `logs/gateway.log:4` (`client=customer-prod`, 200) and `logs/gateway.log:14` (`client=customer-test`, 200) show both environments sending traffic into the same bucket from the start.

6. **Client ids in the log are all lowercase.** A regex search for an uppercase letter inside `client=` returned 0 matches. So the case-folding in `clientid.sh:5` is not what is causing the problem in this log. It is still correct behaviour and should be kept.

7. **Replay harness.** `bin/serve.sh:9-12` reads `<ts> <client>` lines, calls `bucket_of`, then `allow`. It is the same code path as production, so it can reproduce the bug:
   `while read -r ts client; ...  bucket=$(bucket_of "$client")  if allow "$state" "$bucket" "$ts"`
   `README.md:7` says `lib/clientid.sh` is "turns the client id a request carries into the limiter's bucket name", which is the function that is wrong.

## Hypotheses

- **H1 (main, high confidence):** `bucket_of` over-collapses ids. Customer-prod and customer-test (and zeta-prod / zeta-staging) share one bucket, so their combined traffic is limited to 10/min. Test: create a small request file (`<ts> customer-prod` and `<ts> customer-test` interleaved, ~6 each, within one minute) and run `sh bin/serve.sh <file>`. Expect 429s after the 10th request total, even though each client sent only 6. Then run the same with `bucket_of` returning the whole id; expect all 200s.
- **H2 (less likely):** the 429 counts also depend on window alignment (fixed window, `lib/limiter.sh:9` `win=$(( $3 / WINDOW ))`). This would not explain the cross-environment pattern, so it is not the primary cause.

## Open questions

- I did not verify by replay that a single environment, on its own, stays under 10/min. The log shows 429s only on the shared buckets, which suggests each environment alone is within the plan, but I did not count per-minute totals per client id.
- The "since Tuesday" start date is not confirmed. The repo has one commit (`70d754d task t5_throttle`), so there is no history showing when `clientid.sh` changed. The log is from this morning only.
- The intended design for the release-suffix case (e.g. `mobile-ios` -> `mobile`) is not documented beyond the comment at `lib/clientid.sh:2-3`. The fix needs to keep that behaviour and stop collapsing environment suffixes. Someone should confirm which suffixes count as "release" and which as "environment" (e.g. are `-prod`, `-test`, `-staging` always environments?).

## Where to look first

1. `lib/clientid.sh:4-7`: the `bucket_of` function. The `${id%%-*}` expansion at line 6 is the bug. The fix belongs here.
2. `lib/clientid.sh:1-3`: the comment describes the intended rule. Update it to match whatever rule is chosen.
3. `bin/serve.sh:9-12`: the replay loop. Use it to reproduce and verify.
4. `lib/limiter.sh:3-4,17`: LIMIT and WINDOW. Do not change these; they already match the plan (10 per minute). Loosening here would be the wrong fix.

## Not examined

- `.git` internals and the single commit: I did not diff or inspect history, since there is only one commit.
- Full log timeline: I did not compute per-client per-minute counts; the analysis relies on 429 distribution and client names.
- No files were modified. I did not run `bin/serve.sh`, because it needs a request file, and writing one outside the work folder would be refused.
