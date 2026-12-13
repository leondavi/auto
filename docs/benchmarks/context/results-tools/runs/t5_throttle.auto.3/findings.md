# Findings: excess HTTP 429s

**Summary:** The limiter isn't too strict. The bug is in how client ids are turned into bucket names: `bucket_of` cuts the id at the *first* dash, so separate clients that share a prefix (customer-prod/customer-test, zeta-prod/zeta-staging, and also mobile-ios/mobile-android) end up sharing one 10/min bucket. The fix belongs in `lib/clientid.sh`. Leave `LIMIT=10` alone.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` — `%%-*` deletes everything from the first `-` onward. So `customer-prod` and `customer-test` both become `customer`.
2. `lib/clientid.sh:2-3` — the stated intent: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The example in the comment already merges two different clients, so the rule is too broad.
3. `lib/limiter.sh:3` — `LIMIT=10`. The 60 s fixed window (`lib/limiter.sh:9` `  win=$(( $3 / WINDOW ))`) looks correct, and the count is per bucket.
4. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")`. Every request goes through bucket_of before the limiter.
5. logs/gateway.log has 429s only for ids with a dash and a shared prefix: customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. webapp, billing-svc and partner42 got none. (Counted with awk over `client=` on `status=429` lines.)
6. Odd case: mobile-ios and mobile-android also share the bucket `mobile`, but they got no 429s in this log. Also, the log's per-window counts don't line up exactly with this limiter (webapp has up to 12 requests in one minute-aligned window and none were refused), so production may align windows differently. That doesn't change the conclusion.

## Hypotheses
- Cause: the Tuesday change brought in the prefix stripping (or widened it). Check with `git log -p lib/clientid.sh`; the repo has only one commit, so there may be no history.
- How to test the fix: write a requests file where customer-prod and customer-test each send 10 requests in the same minute, then run `sh bin/serve.sh file`. You should get all 200s, and an 11th request from one of them should get 429. Also check that `Customer-Prod` and `customer-prod` map to the same bucket.

## Open questions
- What exactly does the "release suffix" look like? (e.g. `-v1.2`, `-1.4.0`, `-rc1`?) No example of a real suffix exists in the repo or the log. A safe fix: lowercase only, plus strip just a trailing version-like suffix (e.g. `-v?[0-9][0-9.]*` and similar), never arbitrary words. Whether mobile-ios and mobile-android should count as one client is a product decision. They are different clients according to the log.

## Where to look first
- `lib/clientid.sh` — the only place that needs to change.
- `lib/limiter.sh` — leave it unchanged (the plan limit of 10 must stay).

## Not examined
- I didn't read the whole log line by line (277 KB); I only aggregated it with awk.
- No repro script exists (`repro.sh` is missing), and I made no test files because I wasn't allowed to change the repo.
