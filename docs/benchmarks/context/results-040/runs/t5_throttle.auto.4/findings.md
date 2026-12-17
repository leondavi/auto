# Findings: t5_throttle

**Summary:** The limiter itself (10/60 s fixed window) looks right. The cause is the client-id-to-bucket mapping in `lib/clientid.sh`. It cuts off everything after the first dash, so different clients such as `customer-prod` and `customer-test` (and `zeta-prod` and `zeta-staging`) share one bucket of 10 per minute. Fix it in `bucket_of`. Leave LIMIT alone.

## Observations
1. `lib/clientid.sh:6` `  printf '%s' "${id%%-*}"`: this strips the longest `-*` suffix, so `customer-prod` → `customer`, `customer-test` → `customer`, `zeta-prod`/`zeta-staging` → `zeta`, `mobile-ios`/`mobile-android` → `mobile`, `billing-svc` → `billing`.
2. `lib/clientid.sh:2-3` say the intent: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The rule is meant only for SDK release suffixes. It is applied to every dashed id instead.
3. In logs/gateway.log, 429s only hit the clients that share a dashed prefix with another client (I counted with awk over `client=` and `status=`): customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. webapp, partner42, billing-svc, mobile-ios and mobile-android have none.
4. `lib/limiter.sh:3` `LIMIT=10`, and `:9` `  win=$(( $3 / WINDOW ))`: a plain fixed window. I found no bug there.
5. `bin/serve.sh:11` `  bucket=$(bucket_of "$client")`: this is the only place ids are mapped to buckets.

## Hypotheses
- The real environment suffixes (`-prod`, `-test`, `-staging`) are being treated as SDK release suffixes. To test: feed `bin/serve.sh` a requests file in which customer-prod and customer-test each send 6 requests within one minute. Today the later ones get 429. After the fix, all 12 should get 200, and an 11th request from a single client should still get 429.
- Fix direction: only fold the specific known SDK suffixes (for example `mobile-ios` and `mobile-android` → `mobile`, if that is really intended). Otherwise keep the whole lowercased id. Don't use a generic `%%-*`. Keep the lowercasing.

## Open questions
- In the log, the busiest minutes show more than 10 requests from one client with no 429 (for example partner42 has 16 in one 60 s window, and mobile-ios/android have 13/14 while sharing the `mobile` bucket and still get no 429). So the production gateway's windowing or logging may differ from this replay code, or the timestamps may be offset. I did not reconcile this. It does not change the conclusion.
- Which suffixes are really SDK release suffixes is not documented. Only `mobile-ios` is given as an example.
- Git history has a single commit, so I could not see the "since Tuesday" change.

## Where to look first
- `lib/clientid.sh` (the fix goes here).
- `bin/serve.sh`: use it with a small requests file to check the fix.

## Not examined
- I did not replay the log through serve.sh (it would have to be converted to `<ts> <client>` lines first). I did not read the whole log; I only used awk aggregates.
