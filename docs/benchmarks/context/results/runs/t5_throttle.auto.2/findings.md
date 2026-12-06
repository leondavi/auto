# Findings: t5_throttle (excess HTTP 429s)

**Summary:** The limiter itself (10/60 s fixed window) is correct. The cause is client-id normalisation: `bucket_of` cuts everything after the **first** dash, so separate clients such as `customer-prod`/`customer-test` and `zeta-prod`/`zeta-staging` share one bucket and one 10/min quota. The fix belongs in `lib/clientid.sh`, not `lib/limiter.sh`. Keep `LIMIT=10`.

## Observations
1. `lib/clientid.sh:6` `  printf '%s' "${id%%-*}"`: `%%-*` removes the longest match, so it drops everything from the first `-` onwards. `customer-prod` → `customer` and `customer-test` → `customer`.
2. `lib/clientid.sh:1-3` gives the intent: `# The limiter's bucket for a client id. Ids are case-insensitive, and some` / `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` Only a *release suffix* should be removed. Environment names like `-prod`, `-test` and `-staging` should not.
3. The log shows merged buckets: `logs/gateway.log:1530` `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`. Every DEBUG limiter line names bucket `customer` (112 lines) or `zeta` (120 lines). No other bucket appears.
4. The first 429 is at `logs/gateway.log:1528` `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`. All 429s are for customer-prod (67), customer-test (45), zeta-prod (57) and zeta-staging (63). No other client gets any. That fits "both environments cut off at the same time".
5. After line 1528, the merged `customer` bucket goes over 10/min 56 times and `zeta` 60 times. Counted per raw client id, customer-prod goes over only 3 times and customer-test 6 times (awk, keyed by client and `int(ts/60)`). Most of the throttling therefore comes from the merging.
6. `lib/limiter.sh:3` `LIMIT=10` and `lib/limiter.sh:4` `WINDOW=60` match the plan. The fixed-window logic at `lib/limiter.sh:7-18` looks correct. Don't loosen it.
7. `bin/serve.sh:11` `  bucket=$(bucket_of "$client")` is the only place the bucket is used. Input format is `<unix-seconds> <client-id>` (README).

## Hypotheses
- Cause (strongly supported): the "strip release suffix" rule in `bucket_of` is too broad. A likely fix: lower-case the id and strip only a trailing *release/version* suffix, e.g. `-v1.2.3`, `-1.4.0` or `-rc1` (something digit-like), instead of `${id%%-*}`. Test: replay requests where customer-prod and customer-test each send ≤10/min while the total is over 10. All should return 200. Also check that one client sending 11 in a minute still gets a 429, and that `Customer-Prod` and `customer-prod` share a bucket.
- "Since Tuesday" probably means `bucket_of` (or the `%%` form) was changed then. Git has only one commit (`1fa9586`), so there's no history to confirm this.

## Open questions
- What exactly is a "release suffix"? The comment's example, `mobile-ios` → `mobile`, treats a platform name as a suffix, which clashes with keeping `customer-prod` separate. In the log, the `mobile` group (android+ios) would go over 10/min 62 times after line 1528, but mobile clients get **no** 429s and there are no `bucket=mobile` DEBUG lines. So production seems to treat mobile-android and mobile-ios as separate buckets, or uses a different rule. Decide whether the fix keeps every full id separate (simplest, and consistent with the log) or keeps an explicit suffix list. Don't merge distinct clients either way.
- Not settled: are there any real versioned ids (e.g. `sdk-1.2`)? None appear in the log. The client ids are billing-svc, customer-prod, customer-test, mobile-android, mobile-ios, partner42, webapp, zeta-prod and zeta-staging.
- billing-svc goes over 10/min in some raw windows (13 times across the whole log), yet the log shows no 429 for it. So the log may not match this limiter exactly. Don't rely on exact 429 counts.

## Where to look first
- `lib/clientid.sh` (the bug, a single line).
- `bin/serve.sh` for testing. Write a requests file and run `sh bin/serve.sh <file>`.
- `lib/limiter.sh` only to confirm it stays at 10/60.

## Not examined
- I didn't replay the log through `bin/serve.sh`. The sandbox refused piping awk into a command, and I wasn't allowed to create a temp request file. The analysis above uses awk counts over `logs/gateway.log`.
- There are no tests in the repo.
