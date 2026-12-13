# Findings: excess HTTP 429s

**Summary:** The limiter itself is fine (10/60 s fixed window). The bug is in how client ids are turned into buckets: `bucket_of` cuts off everything after the first dash, so `customer-prod` and `customer-test` (and `zeta-prod` and `zeta-staging`) end up sharing one bucket and one quota of 10. The fix belongs in `lib/clientid.sh`. Leave `LIMIT` alone.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` — `%%-*` removes everything from the **first** dash onward. So `customer-prod`, `customer-test` → `customer`; `zeta-prod`, `zeta-staging` → `zeta`; `mobile-ios`, `mobile-android` → `mobile`; `billing-svc` → `billing`.
2. `lib/clientid.sh:1-3` — the intent: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` This heuristic is wrong for real client ids that contain a dash.
3. The only clients that got 429s in `logs/gateway.log` are dashed environment pairs (counted with awk over `client=`/`status=`): customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. Clients without a dash (`webapp`, `partner42`) and `billing-svc` got no 429s. This matches the report that both customer environments were cut off together.
4. `lib/limiter.sh:3` — `LIMIT=10`, which matches the plan. `allow()` (lines 7-18) is a correct fixed-window counter keyed by bucket. Nothing here needs to change.
5. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")` is the only place the bucket is computed.

## Hypotheses
- Proposed fix: make `bucket_of` return the lowercased full id (`printf '%s' "$id"`). If the "release suffix" rule really is needed, remove only a recognisable version suffix (for example `-v1.2.3` or `-1.2.3`) and not every dash. Whether `mobile-ios` and `mobile-android` should share a bucket is a product decision. The comment says they should, but the logs show them as separate clients.
- How to test: build a requests file from the log with `awk '/status=/{split($5,a,"=");print $1,a[2]}' logs/gateway.log` (redirect it into the work folder), then run `sh bin/serve.sh <file>` before and after the fix. customer-prod and customer-test should no longer throttle each other. A single client sending more than 10 requests in one 60 s window must still get 429s.

## Open questions
- Some single clients have more than 10 requests in one `ts/60` window in the log (for example webapp 12, partner42 16) but no 429s. Either the production window/alignment or the deployed code differs from this repo, or the logged status is not authoritative. The comparison is still valid for the shared-bucket cause.
- `mobile-ios` and `mobile-android` would also share the `mobile` bucket under the current code, yet they show no 429s in the log. Their volume is probably just low enough. I have not checked this.
- The git history has only one commit, so I could not confirm what changed "since Tuesday".

## Where to look first
- `lib/clientid.sh`: the bug and the fix.
- `bin/serve.sh`: for the replay test.

## Not examined
- I did not replay the log through `bin/serve.sh`, because that needs a requests file and I was told not to create any file except this one.
