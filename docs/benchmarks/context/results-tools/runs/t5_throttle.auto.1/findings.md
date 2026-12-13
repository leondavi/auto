# Findings: excess HTTP 429s

**Summary:** The limiter isn't too strict. The client id → bucket mapping removes everything from the first dash onward. That puts separate clients into one shared bucket: customer-prod and customer-test both become "customer", and zeta-prod and zeta-staging both become "zeta". So two clients share one 10/min allowance. The fix belongs in `lib/clientid.sh`. Leave `LIMIT=10` alone.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` — `%%-*` removes everything from the **first** dash onward. So `customer-prod`, `customer-test` → `customer`, and `zeta-prod`, `zeta-staging` → `zeta`.
2. `lib/clientid.sh:2-3` — `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The goal was to strip only an SDK release suffix, but the code strips any dash-suffix. (The example is odd too: "ios" is a platform, not a release.)
3. `lib/limiter.sh:3` — `LIMIT=10`. The fixed-window logic at `lib/limiter.sh:7-18` looks correct: one count per bucket per `ts/60` window.
4. `logs/gateway.log`: in the whole log, only customer-prod (67), customer-test (45), zeta-prod (57) and zeta-staging (63) ever get a `status=429`. webapp, billing-svc, partner42, mobile-ios and mobile-android get 0. Example line: `logs/gateway.log:4` `1796374802 INFO  gateway req=000002 client=customer-prod path=/v2/items status=200 latency_ms=36`.
5. Per 60 s window (`int(ts/60)`), these clients often get 429 while their **own** count is well under 10. Example: customer-test window 29939620 has 2 requests, both 429. zeta-prod window 29939606 has 4 requests, 3 of them 429. That only makes sense if the count is shared with a sibling id. The command I used: `awk '/req=/{...n[client" "int($1/60)]++...}' logs/gateway.log`.
6. Odd point: webapp and billing-svc go over 10 in some windows (billing-svc in 6 windows) but never get a 429. mobile-ios and mobile-android get no 429 either, even though they would share a "mobile" bucket. So the production gateway may not match this repo exactly (window alignment, or a different version). I did not resolve this. It doesn't change the diagnosis.

## Hypotheses
- Cause (strongly supported): bucket collision at `lib/clientid.sh:6`, probably added Tuesday. `git log` shows only one commit, so I couldn't confirm the date.
- Fix: the bucket should be the full lower-cased id. If release suffixes really must merge, strip only a real version suffix, for example a trailing `-v?[0-9][0-9.]*` such as `webapp-1.4.2` → `webapp`. Never strip environment or platform names like `-prod`, `-test`, `-staging`, `-ios`. To test: build a requests file from the log (`awk '/req=/{split($5,a,"=");print $1, a[2]}' logs/gateway.log > reqs.txt`, written inside the work folder) and run `sh bin/serve.sh reqs.txt`. Check that no client gets a 429 in a window where its own count is ≤10, and that it still gets one on request 11+.

## Open questions
- What do the real SDK release suffixes look like? No example in the repo. Should `mobile-ios` and `mobile-android` stay separate clients? Under the plan ("per client") they probably should.
- Why are webapp and billing-svc not throttled in the log when they go over 10? See observation 6.

## Where to look first
- `lib/clientid.sh` — the bug, and where the fix goes.
- `bin/serve.sh` — the replay harness for verification.
- `lib/limiter.sh` — leave it unchanged (LIMIT must stay 10).

## Not examined
- The full contents of the log (261 KB). I only analysed it with awk totals per client and window.
- No repro.sh or tests exist in the repo.
