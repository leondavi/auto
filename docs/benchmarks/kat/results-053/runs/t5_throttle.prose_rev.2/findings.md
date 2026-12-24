# Findings

**Summary:** The limiter (10/min) is not too strict. `bucket_of` in `lib/clientid.sh` cuts every client id at the first dash, so distinct clients that share a prefix (customer-prod and customer-test; zeta-prod and zeta-staging) land in one bucket and share one 10/min budget. The fix belongs in `lib/clientid.sh`. I did not run a replay (see Not examined).

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`. `%%-*` removes the longest suffix starting at the first `-`. So `customer-prod` and `customer-test` both become `customer`, and `zeta-prod` and `zeta-staging` both become `zeta`.
2. `lib/clientid.sh:1-3` (the comment that states the intent): `# The limiter's bucket for a client id. Ids are case-insensitive, and some` / `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The stripping was meant for SDK release suffixes. It also hits environment or service names such as `-prod`, `-test` and `-staging`.
3. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`, and `bin/serve.sh:12` passes it to `allow`. The bucket name is the only thing that decides which requests share a counter.
4. `lib/limiter.sh:3`, `lib/limiter.sh:4`: `LIMIT=10` and `WINDOW=60`. This is a plain fixed window. `lib/limiter.sh:13-17` reads and increments the counter correctly per bucket, and I found no bug there.
5. `logs/gateway.log` has `client=` and `status=` fields per request. I counted lines per client and status with awk. Only the clients that share a prefix with a sibling were throttled:
   - customer-prod: 249 ok, 67 429
   - customer-test: 219 ok, 45 429
   - zeta-prod: 245 ok, 57 429
   - zeta-staging: 239 ok, 63 429
   - Never throttled: webapp, billing-svc, partner42, mobile-ios, mobile-android.
   This matches the customer's report that both environments were cut off together.
6. `git log` shows one commit (`cbeb6a9 task t5_throttle`), so there is no history to show when the dash-stripping was introduced.

## Hypotheses
- Cause: the shared bucket from observation 1. To test it, run `sh bin/serve.sh` on a file with 6 requests from `customer-prod` and 6 from `customer-test` in the same minute. Expect the last 2 to get 429, although each client sent only 6. After the fix, all 12 should return 200.
- Possible fix: keep lowercasing, and drop only a genuine release suffix instead of everything after the first dash. What counts as a release suffix is undecided (see Open questions). Do not raise `LIMIT`, because the task forbids loosening the limiter.
- "Since Tuesday" suggests the dash-stripping or the `customer-*` and `zeta-*` ids appeared then. The repo history can't confirm this.

## Open questions
- What does a release suffix look like in real traffic? `mobile-ios` and `mobile-android` are in the log, but whether they should share one budget is unclear. The comment says `mobile-ios` should map to `mobile`. Their names look like platforms, not release suffixes. Real examples such as `mobile-2.3.1` or `-v2` would settle it. The next agent should pick a rule that keeps the documented behaviour and separates `-prod`, `-test` and `-staging`, and say which rule it chose.
- Whether the Tuesday change was in the ids clients send or in this code. I can't tell from the repo.

## Where to look first
- `lib/clientid.sh`: the whole fix is probably here, in `bucket_of`.
- `bin/serve.sh`: use it to reproduce and verify, since it prints one status per input line.
- `logs/gateway.log`: use it to build a regression input. Lines are `<ts> INFO gateway req=N client=X path=... status=...`.

## Not examined
- I did not run `bin/serve.sh` or `repro.sh`, and did not replay the log through the limiter. The cause comes from reading the code and counting log statuses.
- I did not check the exact timing of each 429 against 10-per-window counts. Fixed-window edge effects (bursts at a window boundary) are not the cause here but are not ruled out as a minor factor.
- Lines in the log other than request lines (such as `health ok`) were skipped as irrelevant.
