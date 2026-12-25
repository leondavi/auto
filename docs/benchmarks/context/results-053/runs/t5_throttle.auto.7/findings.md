# Findings

**Summary:** The limiter itself (10/60s fixed window) is fine. The bug is in client-id normalisation: `bucket_of` strips everything after the *first* dash, so distinct clients with a shared prefix (customer-prod + customer-test, zeta-prod + zeta-staging) share one 10/min bucket. The fix belongs in `lib/clientid.sh`, not `lib/limiter.sh`.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` — `%%-*` removes the longest `-…` suffix, i.e. everything from the first dash. `customer-prod` and `customer-test` both become `customer`; `zeta-prod`/`zeta-staging` become `zeta`.
2. `lib/clientid.sh:1-3` — intent: "some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client." The implementation over-applies this to any dashed id.
3. `logs/gateway.log`: all 429s are on exactly the colliding pairs: zeta-prod 57, customer-prod 67, zeta-staging 63, customer-test 45 (awk count of `status=429`). No 429s for webapp, partner42, billing-svc, mobile-*.
4. `lib/limiter.sh:3` — `LIMIT=10` matches the plan; `allow()` (lines 7-18) looks correct. Do not change it.
5. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")` — only caller; replays a file of `<ts> <client>` lines (`sh bin/serve.sh <file>`).

## Hypotheses
- Fix: only strip a genuine release suffix (e.g. a trailing `-<version>` like `-1.2.3`/`-v2`, maybe `-ios`/`-android` if that is intended), otherwise keep the full lowercased id. Test by building a requests file from the log (`awk '{for(i=1;i<=NF;i++)if($i~/^client=/){sub("client=","",$i);print $1,$i}}' logs/gateway.log`) — awk can't redirect outside repo but can write into repo folder, or feed via serve — and confirm no client gets >10 per minute-window yet customer-prod/test no longer throttled.

## Open questions
- Is "mobile-ios"/"mobile-android" → "mobile" really desired (comment says so, but "ios" is a platform, not a release)? They share a bucket today without 429s in this log. Likely "release suffix" means version strings; decide conservatively and note it.
- What exact suffix format SDKs use — not documented in code; check README.md.
- "Since Tuesday" suggests a recent change to clientid.sh; git history has a single commit, so unverifiable.

## Where to look first
- `lib/clientid.sh` — the bug and the fix.
- `bin/serve.sh` — harness to replay requests for verification.

## Not examined
- README.md (not read). Log not read line-by-line; only aggregated with awk.
