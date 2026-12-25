# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` cuts every client id at the first dash. Distinct clients that share a prefix (`customer-prod`/`customer-test`, `zeta-prod`/`zeta-staging`) end up in one bucket and share one 10/min allowance. The fix belongs in `lib/clientid.sh`, not in `LIMIT`.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`
   It strips everything from the first `-`. The comment at `lib/clientid.sh:2-3` says the intent was "some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client". The code can't tell a release suffix from an environment name.
2. `lib/clientid.sh:5` — `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   The lowercasing is intended ("Ids are case-insensitive"). Keep it.
3. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")`
   The bucket from `bucket_of` is the only key the limiter sees.
4. `lib/limiter.sh:3` — `LIMIT=10` and `lib/limiter.sh:4` — `WINDOW=60`
   These match the plan (10 per minute). `allow()` (`lib/limiter.sh:7-18`) is a plain fixed-window counter per bucket, and I saw no bug in it.
5. `logs/gateway.log` has 232 lines with `status=429`. The per-client totals (requests, then 429s) come from the `client=` field:
   - customer-prod: 316 requests, 67 429s
   - customer-test: 264 requests, 45 429s
   - zeta-prod: 302 requests, 57 429s
   - zeta-staging: 302 requests, 63 429s
   - mobile-android: 291 requests, 0 429s
   - mobile-ios: 270 requests, 0 429s
   - billing-svc: 318 requests, 0 429s
   - webapp: 269 requests, 0 429s
   - partner42: 268 requests, 0 429s
   Only the customer and zeta pairs are throttled.
6. The log has `DEBUG limiter bucket=...` lines. Every one of them has `bucket=customer` or `bucket=zeta`, never `customer-prod`, `customer-test` and so on. The first is `logs/gateway.log` at timestamp 1796376330: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`. Counts reach 19, so more than 10 requests were counted in one window. That is possible only if two or more clients feed one bucket.
7. 429s start at ts 1796376330 (req=001511). That is about 25 minutes into a log that runs 1796374801 to 1796377475. Before that, the log has no 429s and no limiter DEBUG lines. I didn't check why the first 25 minutes are clean. I assume traffic was below the combined limit or the DEBUG logging only starts once a request is rejected.
8. The only git commit is `213c65f task t5_throttle`, so there is no history to show a change on Tuesday.

## Hypotheses
- Root cause (very likely): prefix collapsing in `bucket_of` merges the prod/test (and prod/staging) environments of one customer into a single bucket.
  - To test: run `sh bin/serve.sh` on a file of 6 lines `T customer-prod` and 6 lines `T customer-test` at the same timestamp `T`. Expect all 200 once fixed, and the 11th+ request to be 429 today. Also run 11 lines of `customer-prod` alone: the 11th must still be 429.
- `mobile-ios` and `mobile-android` are also merged into `mobile` today. They aren't being throttled, so their combined rate is probably under 10/min. The fix must not make the limiter looser than the plan, so this needs a decision (see open questions).

## Open questions
- What does a real "release suffix" look like (e.g. `mobile-ios-2.3.1`, `webapp-v2`)? The code and comment only give `mobile-ios` as an example. `mobile-ios` and `mobile-android` look like platform names, not release suffixes, which may mean the comment's example is itself wrong.
- Should the fix key on the full lowercased id, or strip only a known release-suffix pattern such as a trailing version? Full-id keying is the safest reading of "10 per client", but it would split any `client-<release>` ids that should share a bucket.
- Should the spec treat `mobile-ios` and `mobile-android` as separate clients? Nothing in the repo says.
- Is there a stored client list or plan file elsewhere? None exists in this repo.

## Where to look first
- `lib/clientid.sh` — the bug and the place for the fix. Change how the bucket is derived so that environment names (`-prod`, `-test`, `-staging`) are never dropped. Keep the lowercasing.
- `lib/limiter.sh` — don't change it. Leave `LIMIT=10` and `WINDOW=60` as they are.
- `bin/serve.sh` — the harness for reproducing. `sh bin/serve.sh <file>` takes lines of `<unix-seconds> <client-id>` and prints 200 or 429 for each.
- `logs/gateway.log` — evidence only. Check the fix by replaying the `req=` lines (timestamp and `client=` value) through `serve.sh`, and confirm the 429s for the four affected clients go away.

## Not examined
- No `repro.sh` exists in the repo. I didn't write one, because I may only create `findings.md`.
- I did not replay the log through `bin/serve.sh`, so I haven't confirmed that the current code reproduces the logged 429s. Reading the code and the bucket names in the DEBUG lines was enough for me to be confident.
- I didn't check whether the 429 timing relates to the "since Tuesday" report. The log covers one morning only.
- I did not look at fixed-window edge effects, such as bursts across a window boundary. They are the plan's design and not the cause here.
