# Findings: throttling of customer-prod / customer-test

## Summary
The limiter itself (`LIMIT=10` per 60 s fixed window) is correct for the plan. The 429s come from the client-id-to-bucket mapping, which strips everything after the first dash. So `customer-prod` and `customer-test` share one bucket, `customer`, and together get only 10 requests per minute. The same bug merges `zeta-prod` and `zeta-staging` into `zeta`. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations
1. `lib/clientid.sh:4-6` is the bucket function. It strips the release suffix after the first dash, which also strips environment suffixes:
   - `lib/clientid.sh:2-3`: `# some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which`
   - `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   - Effect: `customer-prod` and `customer-test` both map to `customer`. `zeta-prod` and `zeta-staging` both map to `zeta`.
2. `lib/limiter.sh:3` and `:4` set the limits, and the limiter does exactly what it's told:
   - `LIMIT=10`
   - `WINDOW=60`
   It keys state only on the bucket passed in (`lib/limiter.sh:8`, `f="$1/$2"`). It does not know about client ids.
3. `bin/serve.sh:11-12` calls `bucket_of "$client"` and then `allow "$state" "$bucket" "$ts"`. So the bucket from `clientid.sh` is the only key the limiter sees.
4. `logs/gateway.log` shows the two customer environments being throttled together. Each line below is a 429 from the gateway log:
   - `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1539`: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   - `logs/gateway.log:1547`: `1796376347 WARN  gateway req=001526 client=customer-test path=/v2/items status=429 latency_ms=51`
   Earlier, before the window fills, both environments get 200s. Example: `logs/gateway.log:4` (`client=customer-prod ... status=200`) and `logs/gateway.log:14` (`client=customer-test ... status=200`).
5. The same pattern affects the zeta clients:
   - `logs/gateway.log:1533`: `client=zeta-staging ... status=429`
   - `logs/gateway.log:1564`: `client=zeta-prod ... status=429`
6. `README.md:6-7` documents the intended split: `lib/limiter.sh` is the fixed 60 s window, and `lib/clientid.sh` "turns the client id a request carries into the limiter's bucket name". So the bucketing function is the component that is wrong.

## Hypotheses
- **Main (strong):** `bucket_of` strips the environment suffix, so distinct clients share a bucket. Test: replay a file with `customer-prod` and `customer-test` requests interleaved, e.g. 6 of each within one minute. `sh bin/serve.sh <file>` should return 429 for the later ones, even though each client is under 10. After the fix, each should get 10 separately. Also check whether `bucket_of "customer-prod"` returns `customer`.
- **Probably also needed:** the release-suffix case (`mobile-ios` -> `mobile`) must keep working. The fix should strip only a release suffix, not every dash-suffix. Test with `mobile-ios` and `mobile-android`, which should both map to `mobile`, plus `customer-prod` and `customer-test`, which should stay distinct.
- The log's `client=` values appear to be the full ids. The replay format is `<ts> <client>`, which is separate from the gateway log format, so this should be fine.

## Open questions
- Which id suffixes are release suffixes (to strip) and which are environment suffixes (to keep)? The code does not say. The fix needs a rule, for example strip only when the suffix is a version-like token, or keep the full id as the bucket. Check with the team or the SDK docs before deciding.
- Whether the `zeta-*` clients are on the same plan. The task only mentions the customer case.
- I did not verify the "since Tuesday" timing against the log, because the log covers only this morning.

## Where to look first
- `lib/clientid.sh`: the root cause. Line 6 is the bucket function that strips at the first dash.
- `lib/limiter.sh`: correct. Do not loosen `LIMIT` or change `WINDOW`. The limit must stay at 10 per client per minute.
- `bin/serve.sh`: the replay harness. Use it to reproduce.
- `README.md`: states the intended design.

## Not examined
- `.git` history (no changes made to the repo, and `git log` was not run). I could not tell when the dash-stripping line was introduced. A `git log -p lib/clientid.sh` would show whether it is recent (consistent with "since Tuesday").
- The full 262 KB `logs/gateway.log`. I only searched for `customer`, `mobile`, and `status=429`. I did not check every client or the overall 429 rate.
- Any gateway code outside `lib/` and `bin/`. The repository seems to contain only these files.
