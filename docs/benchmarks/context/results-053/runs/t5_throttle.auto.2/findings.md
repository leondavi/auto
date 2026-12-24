# Findings

**Summary:** The limiter itself (10/60 s fixed window) is fine. The cause is the client-id normalisation in `lib/clientid.sh`: it strips everything after the *first* dash, so separate clients like `customer-prod` and `customer-test` end up sharing one bucket (`customer`). The fix belongs in `bucket_of`. Do not touch LIMIT.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` — `%%-*` removes everything from the first `-` onward. So `customer-prod`/`customer-test` → `customer`, `zeta-prod`/`zeta-staging` → `zeta`, `mobile-ios`/`mobile-android` → `mobile`, `billing-svc` → `billing`.
2. `lib/clientid.sh:2-3` — `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The stated intent is to drop an SDK *release suffix*. The example itself is questionable, since mobile-ios and mobile-android look like distinct clients. Environment names (`-prod`, `-test`, `-staging`) and names like `billing-svc` are real parts of the id.
3. Counts from `logs/gateway.log` (client, requests, 429s): customer-prod 316/67, customer-test 264/45, zeta-prod 302/57, zeta-staging 302/63. Every other client has 0 429s (webapp, billing-svc, partner42, mobile-ios, mobile-android). Only the dashed pairs that share a prefix get throttled, which matches the merged-bucket explanation. The customer saw both environments cut off at once because they share one bucket.
4. `lib/limiter.sh:3` — `LIMIT=10` and `lib/limiter.sh:4` — `WINDOW=60` are already at plan level. The logic at `lib/limiter.sh:7-18` looks correct for a fixed window.
5. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")` is the only caller. Usage: `sh bin/serve.sh <file of "ts client" lines>`.

## Hypotheses
- Fix: key buckets on the full lowercased id, or strip only a real release suffix (for example a trailing `-<digits/semver>` like `-1.2.3` or `-v2`), never an environment or name part. Test it by extracting `ts client` from the log (`awk '/client=/{match($0,/client=[^ ]+/);print $1, substr($0,RSTART+7,RLENGTH-7)}' logs/gateway.log > reqs`, written inside the repo folder) and running `sh bin/serve.sh reqs`. Then check that customer-prod and customer-test throttle independently, and that no single id gets more than 10 × 200s per minute window.
- "Since Tuesday" probably lines up with whichever change added the `%%-*` stripping. Git history has only one commit, so this can't be confirmed.

## Open questions
- Which release-suffix formats really exist? None show up in this log: every client id is either plain or `name-env`/`name-kind`. Should mobile-ios and mobile-android share a bucket? The comment says yes, but they look like separate clients. Recommendation: only strip suffixes that look like versions.
- Even taken alone, some clients go over 10 in a given minute (minutes with more than 10 requests: customer-prod 5, billing-svc 6, zeta-* 3, others 1–2). Yet billing-svc etc. got 0 429s in the log, so the log's statuses may not come exactly from this code (another bucket key, or a sliding window). After the fix, those clients *should* get some 429s at the plan limit. That is expected and is not a regression.

## Where to look first
- `lib/clientid.sh` (the fix goes here)
- `bin/serve.sh` (to replay and test)

## Not examined
- The full log beyond the per-client and per-minute aggregates. I found no WARN/ERROR/deploy lines.
