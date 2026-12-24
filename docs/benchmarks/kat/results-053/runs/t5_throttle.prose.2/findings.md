# Findings: customer-prod / customer-test throttled together

## Summary

The limiter itself is not too strict: `LIMIT=10` per 60 s matches the plan. The bug is in the client-id-to-bucket mapping. `bucket_of` strips everything after the first dash, so `customer-prod` and `customer-test` (and `zeta-prod` / `zeta-staging`) all share one bucket, `customer` (`zeta`). Both environments then draw from a single 10-per-minute budget, which is why they were cut off together. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **The mapping strips the environment suffix.** `lib/clientid.sh:6`:
   `printf '%s' "${id%%-*}"`
   `%%-*` removes the longest suffix starting at the first `-`, so `customer-prod` -> `customer` and `customer-test` -> `customer`. The comment at `lib/clientid.sh:2-3` says the intent was only to drop a release suffix (`mobile-ios` -> `mobile`), and says it "must not count as a separate client". It does not say that `-prod`/`-test` should be merged; the stripping is over-broad relative to that intent.

2. **The limit itself is correct.** `lib/limiter.sh:3`: `LIMIT=10`, and `lib/limiter.sh:4`: `WINDOW=60`. Comment at `lib/limiter.sh:2`: `# The plan says 10 per client per minute. (Ops asked whether 10 is too strict.)`. The window is keyed on `$3 / WINDOW` (`lib/limiter.sh:9`), a fixed 60 s window, which matches the stated plan.

3. **The log shows the shared bucket directly.** `logs/gateway.log:1529`:
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   and `logs/gateway.log:1528`:
   `1796376348 WARN  gateway req=001528 client=customer-test path=/v2/items status=429 latency_ms=26`
   The `count` is incremented by requests from both `customer-prod` and `customer-test` (e.g. `logs/gateway.log:1539`: `client=customer-prod ... status=429`, followed by `logs/gateway.log:1540`: `bucket=customer ... count=12`). Within the same window `29939605`, the counts climb past 10 with mixed client ids. Zeta shows the same pattern: `logs/gateway.log:1534`: `bucket=zeta window=29939605 count=19 limit=10`, with `zeta-prod` and `zeta-staging` both returning 429.

4. **Early traffic is allowed, so the breakage is not visible until the window fills.** `logs/gateway.log:1-5` show `client=zeta-staging`, `client=customer-prod`/`customer-test`, and `client=webapp` returning 200 at the start. The 429s begin once a single window gets more than 10 combined requests (first visible at `logs/gateway.log:1528`).

5. **Other bucket names do not collide in the log.** `client=webapp` (no dash) maps to `webapp`, unaffected. The log has no uppercase client ids (grep for `client=[^ ]*[A-Z_]` returned none), so the lowercase step at `lib/clientid.sh:5` is not exercised here.

6. **The repo has one commit.** `git log -- lib/clientid.sh lib/limiter.sh` shows only `bf0bbaf task t5_throttle` (2026-12-24), which added both files. There is no earlier history to diff. The report says the problem started "since Tuesday", which the repo cannot confirm.

## Hypotheses

- **H1 (most likely, supported by observations 1 and 3):** `bucket_of` collapses `<client>-<env>` into `<client>`, so prod and test share a 10/min budget. Test: `sh bin/serve.sh <file>` with a requests file containing alternating `customer-prod` and `customer-test` lines within the same 60 s window. Expect the 11th request overall to get 429 even though each environment has sent only 5-6. Then, with `bucket_of` changed to keep the full id (only case-folding and dropping a release suffix, if one is defined), the same file should allow 10 per environment.
- **H2 (fix shape, not yet tested):** the release-suffix rule the comment describes (`mobile-ios` -> `mobile`) is a separate concern from the environment. A fix that keeps environments distinct needs to decide which suffixes are release suffixes. The next agent should confirm the exact set of ids in use before choosing the rule. From the log, the ids seen are `webapp`, `billing-svc`, `zeta-prod`, `zeta-staging`, `customer-prod`, `customer-test`.
- **H3 (not supported):** the limiter arithmetic in `lib/limiter.sh:7-18` is wrong. I did not find a bug there. Its counting matches the log's `count` values (incremented per request, compared with `-le LIMIT`).

## Open questions

- Which suffixes are genuinely release suffixes that should be merged (the `mobile-ios` case)? Nothing in the repo lists them. `billing-svc` has a dash too, so the current rule maps it to `billing`; whether that is wanted is unknown.
- Whether "since Tuesday" lines up with a deploy is not visible in the repo. The log has no timestamps annotated with a deploy event that I found.
- Whether any client sends uppercase ids, which `lib/clientid.sh:5` lowercases. The current log has none.

## Where to look first

- `lib/clientid.sh:4-7` - the bucket mapping. This is the root cause; the fix most likely goes here.
- `lib/clientid.sh:1-3` - the comment that states the original intent.
- `lib/limiter.sh:3-4` - confirms the limit and window are correct; no change needed.
- `logs/gateway.log:1528-1540` - clearest evidence of the shared `customer` bucket.
- `bin/serve.sh:9-12` - the replay loop; it calls `bucket_of` and then `allow`, so a fix to `bucket_of` flows through with no change here.

## Not examined

- `bin/serve.sh` was read but not run. I did not execute the replay, because the shell policy here limits what I can run, and the bucket collision is clear from reading `lib/clientid.sh:6` and the log.
- `.git` objects were not inspected beyond `git log`. There is no earlier revision of `lib/clientid.sh` to compare.
- The full log (262 KB) was searched, not read end to end. I sampled the first lines and the 429 region around lines 1528-1706. Other 429 patterns later in the log were not checked individually.
