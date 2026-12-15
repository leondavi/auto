# Findings

- **Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` cuts everything after the first dash, so distinct clients such as `customer-prod` and `customer-test` share one bucket ("customer") and share one 10/min budget. The fix belongs in `lib/clientid.sh`. Leave `LIMIT=10` alone.

## Observations
1. `lib/clientid.sh:5-6`:
   `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   `  printf '%s' "${id%%-*}"`
   `%%-*` removes everything from the first `-`. So `customer-prod` and `customer-test` both become `customer`. `zeta-prod` and `zeta-staging` both become `zeta`. `billing-svc` becomes `billing`.
2. `lib/clientid.sh:1-3` says the intent: "some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client." The code applies this to every id. `-prod`, `-test` and `-staging` are environment names. The only evidence in this repo for a "release suffix" is the `mobile-ios` example in that comment, and I could not confirm it is real.
3. `lib/limiter.sh:3,17`: `LIMIT=10` and `[ "$count" -le "$LIMIT" ]`. Fixed 60 s window, and the logic looks correct. `lib/limiter.sh:2` says the plan is "10 per client per minute".
4. `bin/serve.sh:11`: `bucket=$(bucket_of "$client")`. This is the only caller of `bucket_of`. `bin/serve.sh` replays `<unix-seconds> <client-id>` lines and prints 200 or 429.
5. Log evidence. I counted `req=` lines by client and status in `logs/gateway.log`:
   - `customer-prod` 429 x67 (200 x249)
   - `customer-test` 429 x45 (200 x219)
   - `zeta-prod` 429 x57 (200 x245)
   - `zeta-staging` 429 x63 (200 x239)
   - Never throttled: `webapp`, `billing-svc`, `partner42`, `mobile-ios`, `mobile-android`.
   - Only the clients that share a prefix with a sibling and are busy get 429s. That matches the shared-bucket cause. `zeta-*` is affected too, not only the customer.
   - First 429, line 1528: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - Both customer environments were cut off together, e.g. line 1539: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
6. The repo has a single commit (`2a3b68d task t5_throttle`), so git history says nothing about what changed on Tuesday.

## Hypotheses
- Cause (high confidence): the greedy dash-stripping in `bucket_of` merges environments into one bucket. Each environment is well under 10/min, but the pair is over.
- To test: write a requests file with 6 lines `T customer-prod` and 6 lines `T customer-test` in the same minute, then run `sh bin/serve.sh file`. Today requests 11-12 return 429. After the fix all 12 should return 200.
- Also check that 11 requests from one client in a minute still give a 429 on the 11th. The limit must not loosen.

## Open questions
- Which suffixes are truly SDK release suffixes? The only evidence is the `mobile-ios` example in the comment. Does `mobile-ios` plus `mobile-android` really count as one client? The log gives no 429 for either, so it can't settle this.
- Is there a clients or plan list elsewhere that the real fix should read? I found none in the repo.
- The log doesn't show whether the merge has been there since Tuesday. I did not check for earlier 429s, and the log is this morning only.

## Where to look first
- `lib/clientid.sh`: the fix. Stop treating the whole dash suffix as removable. Options: strip only a known list of SDK suffixes (e.g. `ios`, `android`), or key on the full lowercased id. Keep the case-insensitivity. The choice depends on the open question about `mobile-*`.
- `bin/serve.sh` and `lib/limiter.sh`: for the verification run only. Don't change `LIMIT`.

## Not examined
- Per-minute request rates per client in the log. I didn't verify each client's per-minute count, since the shared-bucket cause already explains the 429s.
- Whether `mobile-ios` and `mobile-android` really share a bucket under the current code and why they never hit 429. I didn't dig into this. Their rates may just be low.
- `.git` internals and hooks, which are irrelevant.
