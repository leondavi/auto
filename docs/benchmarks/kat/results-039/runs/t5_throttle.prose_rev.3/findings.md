# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients with a dash (`customer-prod` and `customer-test`, `zeta-prod` and `zeta-staging`) share one bucket (`customer`, `zeta`) and share the 10/min budget. The fix belongs in `lib/clientid.sh`. Leave `LIMIT=10` alone.

## Observations
- `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`. This drops everything from the first `-`, so `customer-prod` -> `customer`, `customer-test` -> `customer`, `zeta-prod` and `zeta-staging` -> `zeta`.
- `lib/clientid.sh:1-3` (the comment gives the intent): `# The limiter's bucket for a client id. Ids are case-insensitive, and some` / `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The stripping is deliberate for SDK release suffixes, but it is too broad. `customer-prod` and `customer-test` are environments, not release suffixes.
- `lib/limiter.sh:3`: `LIMIT=10`, and `lib/limiter.sh:4`: `WINDOW=60`. These match the plan. `lib/limiter.sh:8-17` is a plain fixed-window counter keyed by bucket, and I found nothing wrong with it.
- `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`. This is the only place the bucket is derived.
- `logs/gateway.log` (counted with awk on `status=429` lines): 429s by client are customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. Request totals are customer-prod 316, customer-test 264, zeta-prod 302, zeta-staging 302. Every 429 in the log is for a client from one of the two pairs that collapse together. The log's first lines show the format, e.g. line 14: `1796374812 INFO  gateway req=000012 client=customer-test path=/v2/items status=200 latency_ms=36`. I did not read the whole log.
- The same log has no 429s for `webapp`, `partner42` and `billing-svc`, which have no dash or are not paired. The log has none for `mobile-android` (291 requests) or `mobile-ios` (270) either.

## Hypotheses
- Root cause (high confidence from the code, not yet run): the shared bucket. Test: make a requests file with 6 lines of `T customer-prod` and 6 of `T customer-test` at the same second T. Run `sh bin/serve.sh file`. Today the 11th and 12th get 429. After the fix, all 12 should return 200, since each client has its own 10/min.
- The log shows no 429s for `mobile-android` and `mobile-ios`, which also collapse to `mobile` by the same code. That may be because their requests are spread out, or because the real gateway in the log differs from this replay. I did not check this. The timing of the 429s per client would settle it.
- Suggested fix direction, not applied. Strip only a real release suffix, and keep environment names like `prod`, `test` and `staging` as part of the bucket. Options:
  - Strip only suffixes that look like SDK releases. Which ones those are needs confirming, because only `mobile-ios` and `mobile-android` are documented, and these may have to remain one client.
  - Use an explicit allow-list of SDK prefixes to fold, such as `mobile`.
  - Stop folding altogether.
  Keep lowercasing. Do not touch `LIMIT`.
- Whichever option is chosen, the next agent should check that `mobile-ios` and `mobile-android` still behave as the comment intends. That is a decision to make or confirm, not something I settled.

## Open questions
- What is the intended rule for "release suffix"? There is no spec in the repo. The only example is `mobile-ios` -> `mobile`, and that is odd, because `ios` is a platform, not a release.
- Why does the log show no 429s for the `mobile*` clients? See the hypotheses above.
- "Since Tuesday": `git log` has only one commit (`6d325c4 task t5_throttle`), so I could not see when the stripping was introduced. I did not run `git log -p`.

## Where to look first
1. `lib/clientid.sh:4-7` is the fix site.
2. `bin/serve.sh` is the repro harness (`sh bin/serve.sh <file>`, lines `<ts> <client>`).
3. `lib/limiter.sh` is only for confirming it is correct. It needs no change.

## Not examined
- Most of `logs/gateway.log`: it is 262 KB, so I used only awk counts by client for 429s and requests. I did not check 429 timing, or whether the two customer environments were cut off at the same moment this morning.
- The `.git` history and the `.sample` hooks.
- I did not run `bin/serve.sh`, so the repro above is untested.
