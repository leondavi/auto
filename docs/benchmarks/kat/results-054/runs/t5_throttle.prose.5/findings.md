# Findings: 429s for customer-prod / customer-test (and zeta-prod / zeta-staging)

## Summary

The limiter's threshold is correct (10 per bucket per 60 s). The cause is in the bucket-name mapping: `bucket_of` strips everything after the first dash, so every environment of one customer shares one bucket. `customer-prod` and `customer-test` both count against bucket `customer`, and `zeta-prod` and `zeta-staging` both count against `zeta`. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **The bucket mapping truncates at the first dash.** `lib/clientid.sh:6`:
   `  printf '%s' "${id%%-*}"`
   `${id%%-*}` removes the longest suffix starting at the first `-`, so `customer-prod` and `customer-test` both become `customer`.

2. **The comment gives the reason for the truncation, and it covers only release suffixes.** `lib/clientid.sh:2-3`:
   `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which`
   `# must not count as a separate client.`
   The example is an SDK release suffix. Environment suffixes (`-prod`, `-test`, `-staging`) are not mentioned. The rule was applied to every dashed id.

3. **The limiter logic looks correct.** `lib/limiter.sh:3-4`: `LIMIT=10` and `WINDOW=60`. `lib/limiter.sh:9`: `win=$(( $3 / WINDOW ))`. `lib/limiter.sh:13`: `[ "$w" = "$win" ] && count=$c`. `lib/limiter.sh:17`: `[ "$count" -le "$LIMIT" ]`. The window reset and the count comparison are right. The limit is 10 per bucket per minute, which matches the plan, so the limit should not change.

4. **The log shows the shared counter.** `logs/gateway.log:1528-1529`:
   `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   The request is for `customer-test`, but the bucket is `customer`, and the count is 13 against a limit of 10. Other `customer-prod` and `customer-test` lines in the same minute show the same bucket with counts running up past 10 (for example `logs/gateway.log:1539-1540`, `customer-prod`, `bucket=customer count=12`).

5. **The first 429s are for the two customer environments and for zeta.** `logs/gateway.log:1528` is `client=customer-test`, `:1533` is `client=zeta-staging`, and `:1539` is `client=customer-prod`. The first 429 is at ts `1796376330`, about 2.5 minutes after the first request (`logs/gateway.log:1`, ts `1796374801`). Those first customer 429s occur while the customer bucket is over 10 in a single window.

6. **Clients with no dashed sibling are not throttled.** A grep for 429s on `webapp`, `partner42`, `mobile-ios`, `mobile-android`, and `billing-svc` returned 0 matches. The 429s are confined to the `customer-*` and `zeta-*` ids.

7. **Log bucket names confirm the mapping.** `logs/gateway.log` has 232 lines matching `bucket=(customer|zeta)\b`. Every one of them is a bucket that came from a dashed client id (`customer-prod`, `customer-test`, `zeta-prod`, `zeta-staging`).

8. **The README describes the mapping only briefly.** `README.md:7`: "`lib/clientid.sh`: turns the client id a request carries into the limiter's bucket name." It does not say that environments are merged.

## Hypotheses

- **H1 (main):** The `customer` and `zeta` buckets are shared across environments because `bucket_of` truncates at the first dash. Each environment should have its own bucket, so each one gets its own 10 per minute. The customer's reported symptom (both environments cut off at once) is consistent with one shared counter.
- **Test for H1:** Build a requests file with one line per request, in the form `<unix-seconds> <client-id>` (the format `bin/serve.sh` expects, see `README.md:3`). Send 6 `customer-prod` and 6 `customer-test` requests within one 60 s window. Under the current code the 12th request returns `429`, which shows the shared bucket. After a fix, all 12 should return `200`, and 11 `customer-prod` requests in one window should still return `429` on the 11th. Run `sh bin/serve.sh <file>`.
- **H2 (fix shape, not verified):** A safer mapping keeps the full lowercased id as the bucket and strips only known SDK release suffixes. For example, only `mobile-ios` and `mobile-android` should map to `mobile`. The comment on `clientid.sh:2-3` says that is the intent. The exact list of suffixes is unknown; see open questions.

## Open questions

- **Which dashed ids are SDK release suffixes, and which are real separate clients?** The log contains `mobile-ios`, `mobile-android` (intended to share a bucket per the comment), `billing-svc` (not a release suffix; currently becomes `billing`), and `partner42`/`webapp` (no dash). The repository does not define the list. `billing-svc` may be a separate client that is currently merged into `billing`, but this is not proven. Nothing in the repo settles it.
- **Is there a larger rule (a registry or a naming convention) for environments?** None was found in the files read.
- **Did the change on Tuesday alter `clientid.sh`?** The working tree is clean, and only one commit (`6a98051 task t5_throttle`) is visible. I did not inspect `git log -p` for history, so I cannot say when the truncation was introduced.

## Where to look first

1. `lib/clientid.sh:4-7` (`bucket_of`) — the cause. Change the mapping here.
2. `lib/clientid.sh:1-3` (the comment) — states the intent. Update it with the rule chosen.
3. `bin/serve.sh:11-12` — calls `bucket_of` and `allow`. No change needed; it is the replay harness and a good test driver.
4. `lib/limiter.sh` — correct as is. The limit must stay at 10 (line 3) and the window at 60 (line 4).
5. `logs/gateway.log:1528-1529` and `:1539-1540` — evidence of the shared bucket.

## Not examined

- `git log -p` / `git show` for history: not examined; I did not check when `bucket_of` changed.
- `.git` objects: not read.
- Running `bin/serve.sh`: not run. I did not create a requests file, and I did not run any commands, because the run is read-only and only `sh bin/*` and similar are allowed. The test in Hypotheses has not been executed.
- The rest of `logs/gateway.log` (262 KB): only sampled. I used targeted greps and read the first 30 lines. The count of 232 bucket lines and the first-429 timestamp came from grep, not a full read.
- Upstream services, the `upstreams=` health lines, and the `latency_ms` values: not relevant to the 429 question and not examined.
