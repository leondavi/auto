# Findings: excess HTTP 429s

**Summary:** The limiter itself is fine (10/60 s fixed window). The cause is the client-id-to-bucket mapping in `lib/clientid.sh`: it cuts off everything from the first dash onward. So distinct clients like `customer-prod` and `customer-test` share one bucket, `customer`, and use up a single 10/min quota between them. The fix belongs in `bucket_of`. Leave `LIMIT` alone.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`: this removes the longest `-*` suffix, so `customer-prod`, `customer-test` → `customer`; `zeta-prod`, `zeta-staging` → `zeta`; `mobile-ios`, `mobile-android` → `mobile`.
2. `lib/clientid.sh:2-3` — the stated intent: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The rule applies to every dash, not only to SDK release suffixes. Environment names like `-prod`/`-test`/`-staging` are separate clients.
3. Status counts per client from logs/gateway.log (awk tally): the only clients that got 429s are dashed ones that share a prefix with another client: customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. Clients without a dash (webapp, billing-svc, partner42) got 0. mobile-ios/mobile-android also got 0 here, probably because their combined rate stays under 10/min. billing-svc has a dash but no sibling client, so its bucket `billing` is not shared.
4. The first 429 is at `logs/gateway.log:1528` — `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`.
5. `lib/limiter.sh:3` — `LIMIT=10`, matching the plan. `allow()` (lines 7-18) looks correct for a fixed window.

## Hypotheses
- The id normalisation was changed on Tuesday to merge SDK suffixes (git history has only one commit, so I could not confirm the date). Test: run `bin/serve.sh` on a requests file (`<ts> <client>` per line) with 10 requests each from customer-prod and customer-test in one minute. Today the last 10 get 429; after the fix, all should get 200.

## Open questions
- Which suffixes are genuine SDK release suffixes? The comment's only example is `mobile-ios` → `mobile`. A safe fix: lowercase only, plus explicitly strip a known list of SDK suffixes (e.g. ios/android), or strip only a version-like suffix. Do not merge environment suffixes (prod/test/staging). Ask product whether mobile-ios and mobile-android should really share a quota.
- There is no repro.sh or test suite in the repo.

## Where to look first
- `lib/clientid.sh` — the fix goes here.
- `bin/serve.sh` — the harness for checking the fix.

## Not examined
- I did not reconstruct per-minute counts from the log to confirm exactly the 10-per-shared-bucket pattern. The per-client tally already points clearly at the shared buckets.
