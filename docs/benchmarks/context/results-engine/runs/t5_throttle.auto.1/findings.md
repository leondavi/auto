# Findings: excess HTTP 429s

**Summary:** The limiter itself is fine. The bug is in how client ids are turned into bucket names: `bucket_of` drops everything from the first dash onward. So `customer-prod` and `customer-test` (and `zeta-prod`/`zeta-staging`, `mobile-ios`/`mobile-android`) all count against one shared limit of 10 per minute. The fix belongs in `lib/clientid.sh`. Leave `LIMIT=10` alone.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`. `%%-*` removes the *longest* match, which means everything after the *first* dash. Result: `customer-prod` → `customer` and `customer-test` → `customer`.
2. `lib/clientid.sh:1-3` gives the intent: `# The limiter's bucket for a client id. Ids are case-insensitive, and some` / `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` Only *release suffixes* were supposed to be removed. Environment names like `-prod` or `-test` are not release suffixes.
3. `lib/limiter.sh:3` — `LIMIT=10`. Lines 7-18 are a correct fixed 60-second window keyed by `$2` (the bucket). Nothing there is wrong.
4. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")`. This is the only place bucket names are made.
5. Log client ids (counted with awk over `logs/gateway.log`): mobile-android, mobile-ios, partner42, billing-svc, webapp, zeta-prod, zeta-staging, customer-prod, customer-test. Every dashed id except `billing-svc` collides with another id.
6. The first 429s, which match the customer's report:
   - `logs/gateway.log:1528` — `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1539` — `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
7. I counted (minute window, client) pairs over 10 requests with awk. Keyed by full lowercased id: **25** windows. Keyed by first-dash prefix, which is the current behaviour: **110** windows. So most of the 429s come from buckets being merged. The 25 full-id windows are real overuse and should still get 429.

## Hypotheses
- Cause (strongly supported): ids are merged by prefix in `bucket_of`. To test, make a requests file with 6 `customer-prod` and 6 `customer-test` lines in the same minute and run `sh bin/serve.sh file`. Right now the last 2 lines get 429. After the fix, all 12 should get 200, and 11 requests from one id should still give one 429.
- Fix direction: keep the lowercasing, and either key on the full id or strip only a real release-suffix pattern (for example a trailing `-v1.2.3`, `-1.4.0` or `-rcN`), never an arbitrary first dash segment. `billing-svc` should stay `billing-svc`.

## Open questions
- Is `mobile-ios` → `mobile` really meant to merge with `mobile-android`? The comment's example says yes, but the platform name doesn't look like a "release suffix". Confirm the real suffix format with the owner. If unsure, keying on the full lowercased id is the safe choice and never looser than the plan for a given client id.
- The report says "since Tuesday", but the git history has only one commit (`c0e4b35`), so I couldn't find which change introduced this.

## Where to look first
- `lib/clientid.sh` — the bug and the fix (line 6).
- `bin/serve.sh` — the harness for checking the fix.

## Not examined
- I did not look at latency or path fields in the log; they don't affect the limiter.
- I did not run `bin/serve.sh` on a converted log. The 25-vs-110 comparison comes from awk only.
