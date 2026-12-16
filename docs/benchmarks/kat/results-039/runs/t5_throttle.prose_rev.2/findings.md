# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients (`customer-prod`/`customer-test`, `zeta-prod`/`zeta-staging`) share one bucket and one 10/min budget. The fix belongs in `lib/clientid.sh`. `LIMIT=10` should stay.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"` removes the longest `-*` suffix, so `customer-prod` and `customer-test` both become `customer`. The comment at lines 1-3 says the dash suffix is a "release suffix" (example `mobile-ios` -> `mobile`). That assumption is wrong for ids where the part after the dash is an environment, such as prod, test or staging.
2. `lib/clientid.sh:5`: `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`. Lowercasing is correct, because ids are case-insensitive. Keep it.
3. `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   The bucket name is `customer`, and the count is 13 against a limit of 10. This is the merged bucket.
4. `logs/gateway.log:1533`: `1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`
   `logs/gateway.log:1534`: `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`
   `zeta-prod` and `zeta-staging` are also merged. The count is 19 in a single window.
5. `logs/gateway.log:1539-1540`: `client=customer-prod ... status=429` with `bucket=customer window=29939605 count=12 limit=10`. This is the same window as line 1529, so customer-prod and customer-test were cut off together. That matches the customer's report.
6. The DEBUG `limiter bucket=` lines show only two distinct buckets, `zeta` (120 lines) and `customer` (112 lines). I counted them with awk. Only 429s get a DEBUG line, so these are the merged ones.
7. `lib/limiter.sh:3-4,7-18`: `LIMIT=10`, `WINDOW=60`, with a fixed window per bucket (`win=$(( $3 / WINDOW ))`). The logic looks correct and matches the plan of 10 per client per minute. The merge happens upstream in the bucket name.
8. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`. This is the only caller of `bucket_of`. It is a replay tool that reads `<unix-seconds> <client-id>` lines.
9. The log has other dashed ids that I did not check for 429s. `billing-svc` (log lines 7-8) and `mobile-android` (line 9) also collapse to `billing` and `mobile`. Clients like these could be wrongly merged with any other `billing-*` or `mobile-*` id.

## Hypotheses
- **Cause (high confidence):** the first-dash truncation in `bucket_of`. The 429s hit only clients whose ids share a prefix with another active client. Test it by replaying the same client ids through `sh bin/serve.sh <file>`. For example, put 6 requests from `customer-prod` and 6 from `customer-test` in the same minute. After the fix, all 12 should get 200 and nothing should be throttled. Now, requests 11 and 12 get 429.
- **Why it started Tuesday:** I could not tell. The repository has a single commit (`611ed58 task t5_throttle`), so there is no history to check. Possibly a new `-prod`/`-test` client was onboarded, or the truncation was recently added.
- **Fix direction:** the SDK release suffix and the environment suffix look the same, so a rule that just strips after the dash cannot tell them apart. Options are to strip only known SDK release suffixes (an explicit allow-list or a pattern such as a trailing version/platform token), or to keep the full lowercased id as the bucket. The comment says `mobile-ios` should map to `mobile`, so the next agent should decide which one to use. The second option is safest for the 10/min plan. Do not touch `LIMIT`.

## Open questions
- Which dash suffixes are real SDK release suffixes (`-ios`, `-android`?) and which are separate clients or environments (`-prod`, `-test`, `-staging`)? Nothing in the repository says. I did not find a client registry.
- Is `mobile-android` meant to share a bucket with `mobile-ios` under `mobile`? The comment in `lib/clientid.sh` says so. Whether that is still wanted is a product decision.
- What changed on Tuesday? There is no git history to show it.

## Where to look first
1. `lib/clientid.sh:4-7`: the bug and the fix location.
2. `logs/gateway.log:1528-1542`: example 429s, to use as test cases for the fix.
3. `bin/serve.sh`: use it to reproduce and verify the fix.
4. `lib/limiter.sh`: should need no change.

## Not examined
- The full gateway log. I only read the first 15 lines and searched for WARN/DEBUG limiter lines and counts. I did not review the other clients' traffic or check for other causes of 429s, such as window-boundary effects of the fixed-window design. The DEBUG counts above 10 are all explained by merged buckets.
- The `.git` internals beyond the commit list.
- No `repro.sh` exists in the repository, and I did not run `serve.sh`.
