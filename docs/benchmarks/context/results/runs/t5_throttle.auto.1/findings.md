# Findings: t5_throttle

**Summary:** The limiter is not too strict. The cause is the client-id-to-bucket mapping in `lib/clientid.sh`. It drops everything after the first dash, so different clients share one 10/min bucket: customer-prod and customer-test both map to `customer`, and zeta-prod and zeta-staging both map to `zeta`. The fix belongs in `bucket_of`. Leave `LIMIT=10` and the window alone.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`. This removes the first dash and everything after it, so `customer-prod` and `customer-test` both become `customer`.
2. `lib/clientid.sh:2-3` — `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The example in the comment is itself wrong: mobile-ios and mobile-android are separate clients, and the rule merges them. The intent was to strip a *release/version* suffix, not every dash-separated part.
3. The log's DEBUG lines show the merged buckets with counts above the limit, e.g. `logs/gateway.log:1529` `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10` (directly after req 001511 from customer-test). There are also many `bucket=zeta ... count=19 limit=10` lines.
4. Only 4 clients ever get a 429: customer-prod 67, zeta-staging 63, zeta-prod 57, customer-test 45 (counted with awk over `status=429`). The first 429 is at `logs/gateway.log:1528`. In both families the prod and test/staging ids start being throttled within seconds of each other, which matches the customer's report that both environments were cut off at once.
5. mobile-ios and mobile-android also share the `mobile` bucket, but no 429s show up for them in this log (lower combined rate). They are still wrongly merged. The same applies to billing-svc → `billing`; it is alone in that bucket, so no visible harm.
6. `lib/limiter.sh:3` `LIMIT=10` and `:4` `WINDOW=60` match the plan. The fixed-window logic (`:7-18`) looks correct per bucket.
7. There are no version-suffixed ids (e.g. `webapp-2.3`) in the log. Client ids seen: mobile-android, mobile-ios, partner42, billing-svc, zeta-prod, zeta-staging, webapp, customer-prod, customer-test.

## Hypotheses
- Confirmed by the code and the log: bucket collision from `${id%%-*}`. The likely fix is to keep the full lowercased id, and to strip only a real release suffix if one is required, e.g. a trailing `-<digits/dots>` such as `-1.2.3` (something like `${id%-[0-9]*}` with a check, or a sed `s/-[0-9][0-9.]*$//`). The "Tuesday" start date is presumably when this dash-stripping was introduced (git history has only one commit, so this can't be checked).
- To test: build a requests file of `<ts> <client>` lines, e.g. 10× `customer-prod` plus 5× `customer-test` in the same minute. Run `sh bin/serve.sh file`. It currently gives 429s; after the fix it should give all 200s. 11× `customer-prod` must still give one 429.

## Open questions
- What exact format do the "release suffixes" the SDKs append have? It isn't in the repo or the log. Assume version-like (digits/dots) and keep case-insensitivity.

## Where to look first
- `lib/clientid.sh` — the only place that needs changing.
- `bin/serve.sh` — harness for reproducing (there is no repro.sh in the repo).

## Not examined
- Nothing beyond these 4 small files and the log. I did not run serve.sh. The analysis was done with grep/awk over the log.
