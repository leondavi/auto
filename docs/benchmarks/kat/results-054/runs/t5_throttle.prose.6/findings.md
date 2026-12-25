# Findings: spurious 429s

## Summary

The limiter itself (LIMIT=10 per 60 s window) is not the problem. `bucket_of` in `lib/clientid.sh` reduces each client id to the text before its first dash, so separate environments of the same customer or product share one bucket (`customer-prod` and `customer-test` both become `customer`; `zeta-prod` and `zeta-staging` both become `zeta`). Their requests are counted together and get throttled as if they were one client. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. `lib/clientid.sh:2-3` documents the intent: `# some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.`
2. `lib/clientid.sh:6` does the stripping: `  printf '%s' "${id%%-*}"`. `%%-*` removes the longest suffix starting at the first `-`, so `customer-prod` -> `customer`, `customer-test` -> `customer`, `zeta-staging` -> `zeta`, `zeta-prod` -> `zeta`.
3. `lib/clientid.sh:5` lowercases the id: `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`. This is fine. No uppercase client ids appear in the log.
4. `lib/limiter.sh:3` `LIMIT=10` and `lib/limiter.sh:4` `WINDOW=60` match the stated plan (10 per client per minute). The limit is not too strict.
5. `lib/limiter.sh:8` builds the state file from the bucket only: `  f="$1/$2"`. The window and counter are keyed on bucket name, so all ids that map to one bucket share a counter.
6. `lib/limiter.sh:15-17` count every request, including rejected ones, before comparing to the limit: `  count=$((count + 1))` / `  echo "$win $count" > "$f"` / `  [ "$count" -le "$LIMIT" ]`. This is a fixed-window design. It is not the cause of the reported problem, but it is worth knowing.
7. `bin/serve.sh:11-12` shows the replay path that uses the bucket: `  bucket=$(bucket_of "$client")` / `  if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`.
8. `README.md:7` says `lib/clientid.sh: turns the client id a request carries into the limiter's bucket name.`
9. Log (`logs/gateway.log`): 232 lines contain `status=429`. All of them are for `client=customer-*` (112 lines, e.g. `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`) or `client=zeta-*` (120 lines, e.g. `1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`). No other client has a 429.
10. Log: 952 lines show `status=200` for `client=(zeta|customer)-<word>`. Those clients are successful individually, which is consistent with two environments sharing one budget of 10/min.
11. Log: `client=` values seen include `zeta-staging`, `zeta-prod`, `customer-prod`, `customer-test`, `webapp`, `billing-svc`, `mobile-ios`, `mobile-android`, `partner42`. Client ids with dashes are common, so the stripping affects more than these two families.

## Hypotheses

- **H1 (main):** Requests from `customer-prod` and `customer-test` (and from `zeta-prod`/`zeta-staging`) are counted in one bucket, so the combined traffic exceeds 10/min and the excess gets 429. Test: run the replay with a requests file containing `<ts> customer-prod` and `<ts> customer-test` interleaved within one 60 s window. Expect the 11th request to be 429 under the current code and 200s for both ids (up to 10 each) after the fix. Note: the replay tool needs a `<unix-seconds> <client-id>` file; `logs/gateway.log` is not in that format, so the test file must be created separately (outside the repo, or in a directory that is allowed).
- **H2:** `mobile-ios` and `mobile-android` also share a bucket (`mobile`). The log has no 429s for them, so this is not causing the reported problem. Whether they should share a bucket is an open question (see below).

## Open questions

- What is the intended bucketing rule? The comment in `lib/clientid.sh:2-3` says a release suffix such as `-ios` should not create a separate client. It does not say what to do with environment suffixes such as `-prod`/`-test`. The fix must keep `mobile-ios` -> `mobile` (if that is intended) while separating environments. One option: strip only known SDK/release suffixes, or stop stripping when the part after the dash is an environment name (`prod`, `test`, `staging`). Needs confirmation of what the plan actually counts as a "client".
- Is the production gateway running these same `lib/` files? The log has no bucket field and the only consumer visible in the repo is `bin/serve.sh`. The log's 429s match this bucket logic exactly, but I could not confirm the live gateway uses this code.
- "Since Tuesday": the repo has one commit (`18de847 task t5_throttle`), so I could not check history to see what changed on Tuesday. The bucket logic may have been introduced at that point, but this is unverified.
- The log's 429s look like the output of a replay or of the live gateway; either way the counts (232 total, all in customer-*/zeta-*) are the evidence for the cause.

## Where to look first

1. `lib/clientid.sh:4-7` (`bucket_of`): the root cause. The fix belongs here.
2. `lib/clientid.sh:1-3` (comment): states the intended behaviour, which the fix must keep for release suffixes.
3. `lib/limiter.sh:3-4` and `:17`: confirm the limit is correct (10/60 s). Do not change it; the task is to avoid loosening the limit.
4. `bin/serve.sh:9-12`: how ids flow into `bucket_of` and `allow`. A test harness can be built from this.
5. `logs/gateway.log`: grep for `status=429` and group by `client=`.

## Not examined

- `.git` history beyond the single commit: only one commit exists, so there is no history of the Tuesday change.
- Any upstream/production gateway code outside this repo: not in the repo.
- `logs/gateway.log` in full: I used targeted greps for status=429, client patterns, and status=200 counts. I did not reconstruct per-window counts to confirm the exact moment each bucket crossed 10.
- I did not run `bin/serve.sh` against a test file, because the log is not in its input format and creating a test file in the repo was not allowed. The hypothesis is reasoned from the code and the log counts, not executed.
