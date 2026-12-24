# Findings: HTTP 429 over-throttling

## Summary

The limiter is not too strict: it counts 10/min per bucket correctly. The bucket key is wrong. `bucket_of` in `lib/clientid.sh` cuts the client id at the first dash, so distinct clients collapse into one bucket. `customer-prod` and `customer-test` both map to `customer`, so they share one 10/min budget. That explains both environments being cut off together. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **Bucket key truncates at the first dash** (most important)
   - `lib/clientid.sh:6`: `printf '%s' "${id%%-*}"`
   - `lib/clientid.sh:5`: `id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   - The comment at `lib/clientid.sh:2` says: `some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client.`
   - `${id%%-*}` removes the longest suffix matching `-*`, so everything from the first `-` onward is dropped. `customer-prod` and `customer-test` become `customer`. `zeta-prod` and `zeta-staging` become `zeta`. `billing-svc` becomes `billing`. `mobile-ios` and `mobile-android` both become `mobile`.

2. **The log shows the shared bucket** (`logs/gateway.log`)
   - Denied lines name the client but carry a bucket count:
     - `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
     - `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
     - `logs/gateway.log:1539`: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
     - `logs/gateway.log:1540`: `1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10`
   - Both `customer-test` and `customer-prod` requests increment the same `bucket=customer` counter in the same window (`29939605`). The count passes 10 with requests from both environments.
   - The same applies to `zeta` (`logs/gateway.log:1534`, `bucket=zeta ... count=19`). That is `zeta-staging` and `zeta-prod` sharing a bucket. Those clients are not named in the task, but they show the same pattern.
   - The `DEBUG limiter` lines only appear for requests that reached the limiter; I did not confirm that every request has one.

3. **First 429 is late in the file**
   - `grep status=429` first matches at `logs/gateway.log:1528`. Lines 1–1527 contain only 200s. The log is ordered by time and by `req=` number; the first throttle is at `req=001511`. That is consistent with the customers being cut off partway through the morning.

4. **Limiter logic is correct for a fixed window** (`lib/limiter.sh`)
   - `lib/limiter.sh:3`: `LIMIT=10`, `lib/limiter.sh:4`: `WINDOW=60`
   - `lib/limiter.sh:9`: `win=$(( $3 / WINDOW ))`. Window index is correct.
   - `lib/limiter.sh:13`: `[ "$w" = "$win" ] && count=$c`. The counter resets when the window changes.
   - `lib/limiter.sh:16-17`: the counter is written before the check, so denied requests also count. Not the cause of the reported problem, but a secondary effect (see Hypotheses).

5. **The replay driver** (`bin/serve.sh`)
   - `bin/serve.sh:11`: `bucket=$(bucket_of "$client")`. Every request goes through `bucket_of`, so the bug affects the whole path.
   - `bin/serve.sh:12`: `if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`
   - The state dir is `mktemp -d`, so counters start empty per run.

6. **README** (`README.md:7`) says `lib/clientid.sh` "turns the client id a request carries into the limiter's bucket name", consistent with the bug being in that function.

## Hypotheses

- **H1 (primary, strong evidence):** the bucket key in `lib/clientid.sh:6` is too coarse. Splitting on the first `-` merges distinct plan-holding clients. Test: change the key so `customer-prod` and `customer-test` map to different buckets, then replay the log's requests (`sh bin/serve.sh <requests-file>`, lines of `<unix-seconds> <client-id>`, built from the log) and confirm that per-client counts stay at or below 10 per window and that the customer 429s disappear.
- **H2 (secondary):** denied requests still increment the counter (`lib/limiter.sh:15-17`). A client that keeps retrying after 429 stays denied for the whole window. This does not cause the over-throttling, but it makes it worse. It may be intended. Test: stop incrementing on deny and see whether the outcome changes.
- **H3 (not tested):** the suffix-stripping rule was meant for SDK release suffixes (e.g. `mobile-ios`, `mobile-android` in the log). Stripping only real release suffixes, or none, might be the correct fix. This is a design question, not a proven bug.

## Open questions

- **Which suffixes must merge?** The comment at `lib/clientid.sh:2` says release suffixes after a dash must not count as separate clients. The log also contains `mobile-ios` and `mobile-android`. It is not clear whether they should share a budget. The task says the plan is "10 requests per client per minute". The next agent needs to decide what counts as a client. A reasonable reading: the full client id is the client, and only known SDK release suffixes are stripped.
- **Is the bucket key the only regression?** I found no git history: `.git` has a single commit (`d8de053 task t5_throttle`), so I could not identify what changed on Tuesday. The comment at `lib/clientid.sh:2` suggests the dash rule was added on purpose, and the bug is in how it was implemented.
- **Did I confirm the fix?** No. I did not run `sh bin/serve.sh` against a requests file. Creating one needed a write outside the allowed paths, so I did not run it.

## Where to look first

1. `lib/clientid.sh:4-7`: `bucket_of`. The bug is on line 6. Fix here.
2. `lib/clientid.sh:1-3`: the comment that defines the intended behaviour. Read it before changing the rule, since it encodes the SDK-suffix requirement.
3. `logs/gateway.log:1528-1540`: concrete evidence of two environments sharing `bucket=customer`.
4. `lib/limiter.sh:3-4`: `LIMIT` and `WINDOW`. Confirm they match the plan (10 per minute). They do. Do not change them to fix this bug.
5. `bin/serve.sh:9-13`: the replay loop, to use when testing the fix.

## Not examined

- `.git` history beyond the single commit. There is no prior version to diff against.
- Log lines other than the 429 and limiter lines, beyond spot checks. I did not verify that every 429 has a matching DEBUG line.
- Per-client totals: I did not count 429s for each real client id, so I cannot give a precise count of how far over the plan each client was.
- Live replay: `bin/serve.sh` was not run (see Open questions).
