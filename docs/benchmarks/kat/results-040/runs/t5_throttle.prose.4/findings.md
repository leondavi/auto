# Findings: HTTP 429 over-throttling (t5_throttle)

## Summary

The limiter is not too strict. Client IDs are collapsed into shared buckets by `bucket_of` in `lib/clientid.sh`, which strips everything after the first dash. So `customer-prod` and `customer-test` both count against one `customer` bucket, and `zeta-prod` and `zeta-staging` share a `zeta` bucket. That explains why both customer environments were cut off together. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **The bucket function drops everything after the first dash** (most important). `lib/clientid.sh:6`:
   `  printf '%s' "${id%%-*}"`
   The comment at `lib/clientid.sh:2-3` says the intent is only for SDK release suffixes: `some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client.` Environment names such as `-prod`, `-test`, and `-staging` are not release suffixes, so this rule merges distinct clients.

2. **The log confirms shared buckets.** The gateway's DEBUG lines name the bucket, and it is the stripped prefix, not the full client id. Example, `logs/gateway.log:1529`:
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   Matching WARN line at `logs/gateway.log:1528`:
   `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   Other examples: `logs/gateway.log:1534` `bucket=zeta window=29939605 count=19 limit=10`, for `client=zeta-staging` (`:1533`); `logs/gateway.log:1540` `bucket=customer ... count=12`, for `client=customer-prod` (`:1539`).
   Searching `bucket=[a-z0-9_]+-` returns zero matches, so no bucket keeps a dash. Every bucket is the stripped form.

3. **Both customers' environments are 429ed in the same window.** The 429s in the log cover `customer-prod` and `customer-test` (`logs/gateway.log:1528-1569` range, e.g. `:1539`, `:1547`, `:1550`) and `zeta-staging`/`zeta-prod` (`:1533`, `:1540`, `:1566`). The 232 `status=429` lines total (count from grep), against 2063 lines containing `client=`.

4. **The limiter logic itself looks correct for a fixed 60 s window with a 10-request limit.** `lib/limiter.sh:3` `LIMIT=10`, `:4` `WINDOW=60`. `:9` `win=$(( $3 / WINDOW ))`. `:13` resets count when the window number changes. `:15-17` increments and returns `count -le LIMIT`. The `LIMIT=10` value matches the plan (10 per client per minute), so the limit should not change.

5. **Minor, not the cause:** `lib/limiter.sh:15-16` increments and writes the counter even for rejected requests. This is a fixed-window design choice. It affects how long a throttled client stays blocked, but it does not cause the over-throttling by itself, since the merged buckets already exceed 10 for both clients.

6. **The `bin/serve.sh` replay tool uses the same functions.** `bin/serve.sh:5-6` sources `lib/clientid.sh` and `lib/limiter.sh`, and `:11` calls `bucket=$(bucket_of "$client")`. Any fix to `bucket_of` will also change the replay tool's output, which is intended.

## Hypotheses

- **H1 (primary, strongly supported):** `bucket_of` (`lib/clientid.sh:4-7`) truncates at the first dash, merging `customer-prod`/`customer-test` into `customer` and `zeta-*` into `zeta`. Test: replay a request file with `customer-prod` and `customer-test` requests interleaved, e.g. 6 requests each within one minute. `sh bin/serve.sh <file>` should print 429 for some of them. With the fix in place, each client should get 10 before any 429 appears.
- **H2 (not yet tested):** The rule for the suffix should be narrower, e.g. strip only a known SDK-suffix set (`ios`, `android`, ...), or strip only after a fixed pattern. Test: check which real client IDs in the log have a dash and whether their suffix is a platform name. From the log I saw `mobile-ios`, `mobile-android`, `billing-svc`, `customer-prod`, `customer-test`, `zeta-prod`, `zeta-staging`, `webapp`, and `partner42` (no dash). Only `mobile-*` looks like an SDK suffix.

## Open questions

- Which client IDs should collapse into one bucket? The comment only justifies `mobile-*`. Ops or the product owner should confirm whether `billing-svc` and any other dashed IDs should be separate.
- "Since Tuesday": I could not check when `lib/clientid.sh` changed. `git log` was refused in this run. The repo has one commit (`22e220d task t5_throttle`), and the `.git/logs/HEAD` file would show history, but I did not read it. This should be confirmed.
- The real gateway (the process that emitted `logs/gateway.log`) is not in this repo. Only the replay tool `bin/serve.sh` is here. The log's DEBUG bucket names match `bucket_of` output, so I am assuming the production gateway uses the same function. This is unverified.

## Where to look first

1. `lib/clientid.sh:4-7`: the `bucket_of` function and the truncation at `${id%%-*}` on line 6. This is the fix site.
2. `lib/clientid.sh:1-3`: the comment describing the intended behavior, which should be kept in line with the fix.
3. `logs/gateway.log:1528-1569`: a clear run of WARN 429 lines with the matching DEBUG `bucket=` lines showing the merge.
4. `lib/limiter.sh:3`: `LIMIT=10`. Do not change this. It already matches the plan.

## Not examined

- `.git` history beyond the single commit: `git log` was refused, and I did not read `.git/logs/HEAD` or the objects. This is why "since Tuesday" is unconfirmed.
- The full 262 KB of `logs/gateway.log`: I used targeted greps and read only the first 30 lines. The conclusion relies on the matched DEBUG/WARN lines and the per-client counts, not a full parse.
- Whether `webapp`, `partner42`, and the other non-dashed clients are ever 429ed. They are not part of the reported symptom.
- Tests: none exist in the repo. I did not run `bin/serve.sh`, because the request file was not provided and the reproduction was not part of this investigation.
