# Findings

- **Summary:** The limiter is not too strict; `bucket_of` in `lib/clientid.sh` truncates client ids at the first dash, so distinct clients (customer-prod/customer-test, zeta-prod/zeta-staging, mobile-ios/mobile-android) share one bucket and exhaust a 10/min limit together. Fix belongs in `lib/clientid.sh`; `LIMIT=10` must stay.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"` — `%%-*` strips everything from the FIRST dash, so `customer-prod` and `customer-test` both -> `customer`. (Comment lines 1-3 say the intent is only to drop an SDK "release suffix", e.g. "mobile-ios" -> "mobile" — but that example is itself wrong: ios and android are separate clients in the log.)
2. `lib/clientid.sh:5`: `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')` — case-folding is fine/intended, keep.
3. `logs/gateway.log` 429 lines log the bucket, not the client, e.g.
   `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   count reaches 11-17 with limit=10 for bucket=customer; also `bucket=zeta` count=19. Buckets seen in DEBUG: only `customer` (112) and `zeta` (120); no per-environment bucket ever appears.
4. Log client ids (counts): billing-svc 318, customer-prod 316, customer-test 264, mobile-android 291, mobile-ios 270, partner42 268, webapp 269, zeta-prod 302, zeta-staging 302. All 237 429s are from the merged buckets (customer, zeta); mobile-* are also merged but happen not to exceed the limit in this log window.
5. `lib/limiter.sh:3-4`: `LIMIT=10`, `WINDOW=60`; fixed window per bucket, logic (`allow`, lines ~8-18) looks correct. Not the bug. Comment says "Ops asked whether 10 is too strict" — red herring.
6. `bin/serve.sh:11-12`: `bucket=$(bucket_of "$client")` then `allow "$state" "$bucket" "$ts"` — bucket name is also used as a file name in the state dir, so any new bucket name must be filename-safe (no `/`).
7. README.md says clientid.sh "turns the client id a request carries into the limiter's bucket name". Input format of replay file: `<unix-seconds> <client-id>`. No tests or repro.sh exist; git history is a single commit, so "since Tuesday" change can't be pinned via git.

## Hypotheses
- Cause (high confidence): first-dash truncation merges environments. Test: build a requests file with 6 x `T customer-prod` and 6 x `T customer-test` in the same 60 s window (same `ts/60`), run `sh bin/serve.sh file`; currently the 11th request gets 429 (combined 12 > 10); after fix, all 200 (6 each), while 11 requests from one id (e.g. customer-prod) must still yield a 429 on the 11th.
- Suggested fix direction: stop collapsing on the dash. Keep lowercase normalization; only strip a suffix that is genuinely a release/version suffix (e.g. a trailing `-v?[0-9.]+` pattern such as `-2.3.1`), not arbitrary words. Simplest safe choice is to return the full lowercased id. Don't touch LIMIT.

## Open questions
- What release-suffix format the SDKs actually send (unknown; no sample in the log — grep for digit-dash ids found none). Decide whether to strip any pattern or just not strip.
- Whether the "since Tuesday" start corresponds to a change to bucket_of (not visible; single commit).
- Whether ids like `Customer-Prod` (case variants) occur in real traffic; log shows only lowercase.

## Where to look first
- `lib/clientid.sh` — the bug and the fix location.
- `bin/serve.sh` / `lib/limiter.sh` — only to confirm bucket name use; should need no change.

## Not examined
- Limiter window-boundary semantics (fixed window allows bursts at edges) — plan limit is stated as 10/min, and it's out of scope.
- Latency/health log lines — unrelated.
- No commands were run beyond reading files and awk/grep on the log; I did not run bin/serve.sh.
