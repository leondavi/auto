# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients (`customer-prod`/`customer-test`, `zeta-prod`/`zeta-staging`, `mobile-ios`/`mobile-android`) share one bucket and one 10/min budget. The fix belongs in `lib/clientid.sh`; leave `LIMIT=10` alone.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`
   `%%-*` removes the longest suffix starting at the first `-`. So `customer-prod` and `customer-test` both become `customer`.
2. `lib/clientid.sh:1-3` — comment: `# The limiter's bucket for a client id. Ids are case-insensitive, and some` / `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.`
   This is the intent behind the stripping. It assumes every dash suffix is a release suffix, but `-prod`, `-test`, `-staging` and `-android` are environment/platform names for distinct clients. The comment's own example is `mobile-ios`, which collides with `mobile-android`.
3. `lib/limiter.sh:3` — `LIMIT=10`. Lines 8-17 are a plain fixed-window counter keyed on the bucket. It looks correct, and the limiter is not the problem.
4. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")`. This is the only caller. It passes the raw client id.
5. `logs/gateway.log`: the DEBUG limiter lines show the shared buckets. Examples:
   - `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   - `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   - `1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10`

   Both customer environments increment the same `bucket=customer` counter, and counts reach 17. The same thing happens with `bucket=zeta` for `zeta-prod` and `zeta-staging`, with counts up to 19.
6. Client ids in the log and how many requests each has: mobile-android 291, partner42 268, mobile-ios 270, billing-svc 318, zeta-prod 302, webapp 269, customer-prod 316, zeta-staging 302, customer-test 264.
   Clients with a 429 in the log (WARN lines): zeta-prod 57, customer-prod 67, zeta-staging 63, customer-test 45. The other five clients have none.
   - `mobile-*` has the same collision, but no `mobile-*` 429 turned up in my counts. I did not check why.
   - `billing-svc` maps to `billing`. That is harmless here, but it would collide with any other `billing-*` client.
   - `webapp` and `partner42` have no dash, so they are unaffected.

## Hypotheses
- Cause (high confidence, not yet run end to end): the prefix collision in `bucket_of`. To test, make a requests file with 6 lines `T customer-prod` and 6 lines `T customer-test` with the same `T`, all within one 60 s window. Run `sh bin/serve.sh file`. Currently requests 11 and 12 get 429. After the fix, all 12 should be 200, because each client has only 6.
- Also check that a real limit-breaker is still throttled: 11 requests from one client in one window should give 10×200 then 429.
- Fix direction: key the bucket on the whole client id, lowercased, and strip only a genuine release suffix. Two options:
  - Strip only a recognised release-suffix pattern, such as `-v?[0-9.]+` or `-<digits>`. This needs a check of what SDKs really send, which is not in the repo.
  - Stop stripping, and make the dash-suffix case an explicit alias list.

  Keep the case-insensitivity (`tr 'A-Z' 'a-z'`). Don't touch `LIMIT`.

## Open questions
- What do real SDK release suffixes look like (e.g. `webapp-1.2.3`, `app-v2`)? The log has none, so the pattern can't be derived from this repo. If `mobile-ios` is a platform and not a release suffix, the comment's example is wrong too.
- Why does "since Tuesday" apply? The git history is one commit (`7624b45 task t5_throttle`), so I couldn't tell when the stripping was introduced. It may have been a recent change in another repo or SDK.
- I did not check whether the two customer environments were throttled at exactly the same moment. The shared bucket would explain it.

## Where to look first
1. `lib/clientid.sh:4-7` — the fix goes here.
2. `lib/limiter.sh` — only to confirm it needs no change. It has no per-client config.
3. `bin/serve.sh:11` — the caller. The fix should not need changing here.

## Not examined
- Most of the 262 KB log. I only counted per-client requests and 429s with awk, and read the first lines and the head of the WARN/DEBUG output. I did not check timing or whether anything other than the shared-bucket collisions caused 429s.
- `.git` internals and history beyond the single commit.
- I ran no repro: I only read the code and the log, so the fix has not been tested.
