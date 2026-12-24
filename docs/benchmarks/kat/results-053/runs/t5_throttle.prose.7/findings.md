# Findings: customer-prod / customer-test throttled together

## Summary

The limiter's bucket key is wrong, not its limit. `bucket_of` truncates every client id at its first dash, so `customer-prod` and `customer-test` (and `zeta-prod` / `zeta-staging`) share one bucket and their requests count against the same 10/min quota. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`. Not yet fixed; nothing in the repo was changed.

## Observations

1. **Bucket function strips everything after the first dash** — `lib/clientid.sh:6`:
   `  printf '%s' "${id%%-*}"`
   `${id%%-*}` removes the longest suffix matching `-*`, i.e. from the first `-` onward. Input `customer-prod` becomes `customer`; `customer-test` also becomes `customer`.

2. **The comment states the intent, and it only covers SDK suffixes** — `lib/clientid.sh:1-3`:
   `# some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` /
   `# must not count as a separate client.`
   Environment names after a dash (`-prod`, `-test`, `-staging`) are the same shape as an SDK suffix, so the truncation merges them. The comment's example is the only case the code was meant for.

3. **Limiter itself is correct for its stated plan** — `lib/limiter.sh:3`: `LIMIT=10`, and `lib/limiter.sh:4`: `WINDOW=60`. Line 2 says `# The plan says 10 per client per minute.` The limit matches the plan, so loosening or tuning it is not the fix.

4. **Log shows the shared bucket being exhausted by both environments** — `logs/gateway.log`:
   - `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   - `logs/gateway.log:1540`: `1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10`
   - `logs/gateway.log:1570`: `1796376361 DEBUG limiter bucket=customer window=29939606 count=11 limit=10` (window rolled over at 60 s boundary)
   - `logs/gateway.log:1520`/`1539`: `client=customer-prod ... status=429` and `client=customer-test ... status=429` in the same minute, same `bucket=customer`.
   The `bucket=customer` value in the DEBUG line is the direct evidence: both client ids were counted under one key.

5. **Other hyphenated ids are merged the same way** — `logs/gateway.log:1534`: `bucket=zeta` for `client=zeta-staging`, and `logs/gateway.log:1565`: `bucket=zeta` for `client=zeta-prod`. So `zeta-prod` and `zeta-staging` also share one quota.

6. **Counts:** 580 log lines match `client=customer-(prod|test)`. The `status=429` lines are many (first 12 seen were all `customer-*` or `zeta-*`); total not counted.

7. **Replay harness uses the same functions** — `bin/serve.sh:5-6` sources `lib/clientid.sh` and `lib/limiter.sh`; `bin/serve.sh:11` calls `bucket=$(bucket_of "$client")`. A fix in `bucket_of` applies to both the harness and any real use.

8. **Log format differs from the replay input format.** Replay input is `<unix-seconds> <client-id>` per line (`README.md:3`). Log lines are `<ts> LEVEL gateway req=... client=... status=...`. Anyone building a replay file from the log must extract `ts` and `client`.

## Hypotheses

- **H1 (main):** The 429s for `customer-*` come from the shared `customer` bucket, not a per-env quota. Each env alone is under 10/min, but combined they exceed it. Test: build a request file with `customer-prod` and `customer-test` interleaved (e.g. 6 each within one 60 s window) and run `sh bin/serve.sh <file>`. Expect 429s after the 10th request under current code, with each env under its own limit. After a correct fix, expect 200 for each env up to 10 individually.
- **H2:** "Since Tuesday" change is in the bucket key, not the limit. Not verified: the repo has one commit (`cda01d3 task t5_throttle`), so there is no git history to date the change. The limiter's `LIMIT=10` may also have been changed; not checkable from git here.

## Open questions

- **Which ids carry an SDK suffix and which carry an environment name?** The right key depends on this. Candidates: keep the full id (simplest, matches "each client per minute" if `customer-prod` and `customer-test` are separate clients); strip only a known SDK suffix list (e.g. `-ios`, `-android`). The plan/config that defines "client" was not in the repo — not found by search.
- **Is `customer` a single client that should have one quota across both envs?** The problem statement says the customer's two environments were both cut off, and says the plan is 10 per client per minute. Whether the plan treats the two envs as one client or two is not in the repo. If two clients, the fix is to key on the full id. If one, the bug is not the bucket but the 429s are right — which contradicts the report, so likely two.
- **Window value in the log.** The DEBUG lines show `window=29939605`/`29939606` and the timestamps are `1796376330`–`1796376361`. `1796376330 / 60 = 29939605.5` → 29939605 (matches). Not a bug, noted for consistency only.
- **Was the bucket change deployed Tuesday?** Could not confirm; git history has a single commit.

## Where to look first

1. `lib/clientid.sh:4-7` — `bucket_of`. The truncation at `${id%%-*}` (line 6) is the cause. Fix candidates: return the full lowercased id, or strip only SDK suffixes.
2. `lib/clientid.sh:1-3` — comment defining the intended behavior; update it to match whatever the fix does.
3. `lib/limiter.sh:3-4` — `LIMIT=10`, `WINDOW=60`. Correct per plan; should not change.
4. `bin/serve.sh:9-13` — replay loop; use it to test the fix with interleaved `customer-prod`/`customer-test` requests.
5. `README.md:6-7` — describes `lib/clientid.sh` as turning "the client id a request carries into the limiter's bucket name"; update if behavior changes.

## Not examined

- **Full `logs/gateway.log` (262 KB, ~1,500+ lines):** searched by pattern only (`status=429`, `client=customer-`, `limiter`, `bucket`). Did not read the whole file, did not count every 429 by client, and did not check whether `webapp`, `billing-svc`, or `mobile-*` ever hit 429 (they share buckets `webapp`, `billing`, `mobile`; if `mobile-ios` and `mobile-android` both exist, they merge too — worth checking the fix covers it).
- **Did not run `bin/serve.sh`.** Output redirection to a file was refused in this headless run, and I did not want to work around that. H1 is untested by execution; supported by code reading and log evidence.
- **No other files were examined** beyond the repo's five non-git files (`bin/serve.sh`, `README.md`, `lib/limiter.sh`, `lib/clientid.sh`, `logs/gateway.log`). No tests exist in the repo.
