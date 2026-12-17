# Findings: t5_throttle

**Summary:** The limiter itself is correct (10/60 s fixed window). The cause is client-id normalisation: `bucket_of` cuts everything after the *first* dash, so separate clients like `customer-prod` and `customer-test` (and `zeta-prod`/`zeta-staging`) share one bucket and one 10/min quota. Fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` — strips from the first `-` onward. `customer-prod` and `customer-test` both become `customer`; `zeta-prod` and `zeta-staging` both become `zeta`; also `billing-svc` becomes `billing` and `mobile-android`/`mobile-ios` become `mobile`.
2. `lib/clientid.sh:1-3` say the intent: "some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client." So only *release suffixes* should be stripped. An environment name like `-prod`/`-test`/`-staging` is not a release suffix. Note that the comment's own example (mobile-ios -> mobile) is questionable too.
3. `lib/limiter.sh:3` — `LIMIT=10` and `lib/limiter.sh:9` — `  win=$(( $3 / WINDOW ))`. These match the plan. Don't change them.
4. In logs/gateway.log, the only clients with `status=429` are customer-prod 67, customer-test 45, zeta-prod 57 and zeta-staging 63 (I counted with awk). Clients without a shared prefix (webapp, partner42) have none. That fits the merged-bucket explanation, and it fits the customer's report that both environments were cut off together.
5. Requests per client in the log: billing-svc 318, customer-prod 316, zeta-prod 302, zeta-staging 302, mobile-android 291, mobile-ios 270, webapp 269, partner42 268, customer-test 264. Separately, I counted 25 (client, minute) pairs with more than 10 requests by the *full* client id. So some 429s are legitimate even after the fix; the limiter shouldn't let everything through.
6. Only one commit (`b8503c1`), so git has no "since Tuesday" diff to compare against.

## Hypotheses
- Root cause: the over-broad `%%-*` strip merges distinct clients. To test, build a requests file (`<ts> <client>` per line, from the log: `awk '/req=/{split($5,a,"=");print $1, a[2]}' logs/gateway.log`). Run it through `sh bin/serve.sh` and compare the 429s with each line's logged `status=`. Repeat after the fix: 429s should drop to exactly the windows where the full id went over 10.
- Why mobile-* and billing-svc show no 429s despite merging: the log comes from production, which may have used a different (older) bucket_of. Or their merged traffic stayed under the limit. Unverified.

## Open questions
- What does a real "release suffix" look like (e.g. `-v2`, `-1.4.3`, `-r12`)? The fix should strip only that pattern (e.g. a trailing `-v?[0-9][0-9.]*`) and keep the rest of the id lowercased. Without more spec, the safest fix is to keep the full lowercased id and strip only a trailing version-like suffix.
- Should `mobile-android` and `mobile-ios` share a bucket? The comment says so, but they look like distinct clients. Confirm with the owner. The plan says "per client".

## Where to look first
- `lib/clientid.sh` (the bug; a 1-line fix).
- `bin/serve.sh` to replay the log and check before/after.

## Not examined
- I did not line up the replay output with the log's statuses one by one. I only checked counts with awk.
- No tests exist in the repo.
