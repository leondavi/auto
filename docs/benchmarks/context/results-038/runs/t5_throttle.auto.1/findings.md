# Findings: t5_throttle

**Summary:** The limit (10 requests per 60 s) is set correctly. The bug is in how client ids are mapped to buckets: `bucket_of` cuts everything after the first dash, so different clients that share a prefix share one bucket. `customer-prod` and `customer-test` both become `customer`, and `zeta-prod` and `zeta-staging` both become `zeta`. The fix belongs in `lib/clientid.sh`. `lib/limiter.sh` should not change.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`. `%%-*` removes everything from the **first** dash onward, so `customer-prod` and `customer-test` both become `customer`. The intent, per `lib/clientid.sh:1-3`, is only to strip an SDK "release suffix" (`"mobile-ios" -> "mobile"`), but this applies to every id that contains a dash.
2. `lib/limiter.sh:3`: `LIMIT=10`, and `lib/limiter.sh:4`: `WINDOW=60`. These match the plan. The fixed-window logic (lines 7-18) looks correct. Leave it alone.
3. In `logs/gateway.log`, every 429 belongs to one of these four clients (counted with awk over `status=429`): customer-prod 67, customer-test 45, zeta-staging 63, zeta-prod 57. These are exactly the two dash-prefixed families that have more than one member.
4. Counting each client on its own with 60-s windows (`int(ts/60)`): 64 of customer-prod's 429s, 45 of customer-test's, 63 of zeta-staging's and 57 of zeta-prod's came in windows where that client had made **10 or fewer** requests. So the throttling comes from the shared bucket, not from the client's own traffic.
5. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`. This is the only place buckets are created.

## Hypotheses
- Fix: make `bucket_of` keep the full lowercased id, or strip only real SDK platform/release suffixes. As written, the comment's own example (`mobile-ios`/`mobile-android` -> `mobile`) also merges two clients. The next agent should decide whether that merge is wanted. The safest fix is to keep the whole lowercased id, which can never be looser than 10 per client. Test it by building a requests file (`<ts> <client>` per line) from the log, e.g. `awk '/client=/{for(i=1;i<=NF;i++)if($i~/^client=/)print $1, substr($i,8)}' logs/gateway.log`, then running `sh bin/serve.sh <file>`. After the fix, the 429s should appear only when a client makes more than 10 requests in a window.

## Open questions
- The statuses in the log do not exactly match this repo's limiter. Some clients went over 10 in a window and still got 200: billing-svc 13 times, partner42 6, mobile-android 5. Also, mobile-ios and mobile-android were never throttled, even though `bucket_of` merges them. Production may run a different build, or a different window alignment or algorithm. I did not resolve this.
- I could not check from git when the change happened ("since Tuesday"). The history has only one commit.

## Where to look first
- `lib/clientid.sh`: the cause and the place to fix it.
- `bin/serve.sh`: the harness for testing.

## Not examined
- I did not replay the log through `bin/serve.sh` (I needed a temp requests file, and the only file I was allowed to create is this one). There is no test suite in the repo.
