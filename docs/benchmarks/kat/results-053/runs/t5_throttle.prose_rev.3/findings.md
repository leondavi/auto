# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` cuts every client id at the first dash. Distinct clients such as `customer-prod` and `customer-test` therefore share one bucket and share one 10/min quota. The fix belongs in `lib/clientid.sh`, and `lib/limiter.sh` should stay unchanged.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   `%%-*` removes everything from the first `-` onward. `customer-prod` and `customer-test` both become `customer`. `zeta-prod` and `zeta-staging` both become `zeta`. `billing-svc` becomes `billing`.
2. `lib/clientid.sh:1-3` (the comment that states the intent): `# The limiter's bucket for a client id. Ids are case-insensitive, and some`
   `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which`
   `# must not count as a separate client.`
   The code strips too much. It treats any dash suffix as a release suffix, but `-prod`, `-test` and `-staging` are environment names that identify separate clients.
3. `lib/limiter.sh:3`: `LIMIT=10`, and `lib/limiter.sh:4`: `WINDOW=60`.
   These match the plan. The window logic at `lib/limiter.sh:7-18` is a plain fixed window per bucket and looks correct.
4. `logs/gateway.log` (the status counts below come from an awk tally; each line has `client=<id> ... status=<code>`):
   - customer-prod: 249 ok, 67 429
   - customer-test: 219 ok, 45 429
   - zeta-prod: 245 ok, 57 429
   - zeta-staging: 239 ok, 63 429
   - These are the only clients that were throttled. All four have a `-env` style id, and each pair shares a prefix.
   - Clients with no dash (`webapp`, `partner42`) had no 429s.
   - `billing-svc`, `mobile-ios` and `mobile-android` had no 429s.
   - Example log lines: `logs/gateway.log:4`: `1796374802 INFO  gateway req=000002 client=customer-prod path=/v2/items status=200 latency_ms=36` and `logs/gateway.log:14`: `1796374814 INFO  gateway req=000012 client=customer-test path=/v2/items status=200 latency_ms=36`.
   - Prod and test interleave in time and are cut off together, which fits a shared bucket.
5. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`
   serve.sh is a replay harness. It calls `bucket_of` and then `allow`, so the bug reaches the limiter only through `bucket_of`.

## Hypotheses
- The cause is observation 1, and I consider it very likely. To test it, make a requests file of `<unix-seconds> <client-id>` lines. For example, put 6 `customer-prod` lines and 6 `customer-test` lines in the same 60 s window, with timestamps in the same `ts/60` window. Run `sh bin/serve.sh file`. Today the 11th request gets a 429. After the fix, all 12 should return 200.
- The suffix rule needs a decision. Options:
  - (a) Strip only known release or platform suffixes, such as a version like `-v2` or `-1.4.2`.
  - (b) Use the full lowercased id as the bucket, and drop the suffix stripping.
  - (c) Strip only the `mobile-*` SDK platform suffixes.
  - Whatever is chosen must keep `customer-prod`, `customer-test`, `zeta-prod` and `zeta-staging` separate. It must also keep the case-insensitivity that the `tr` on line 5 provides.

## Open questions
- The rule for which suffixes are release suffixes is not defined anywhere in the repo. The only example is `"mobile-ios" -> "mobile"`. Under that example `mobile-ios` and `mobile-android` would share a bucket. Whether that is intended is unclear. They show no 429s in the log, so it can't be settled from the data.
- I did not work out whether `billing-svc` is one client or `billing` plus a suffix.
- The log has no bucket or limiter field, so I could not confirm the grouping directly from the log. The argument rests on the code and on which clients were throttled.
- "Since Tuesday" suggests `clientid.sh` changed recently. The repo has only one commit (`0da0a22 task t5_throttle`), so I could not confirm that from history.

## Where to look first
- `lib/clientid.sh:4-7`: the one place to fix.
- `README.md:7`: describes `clientid.sh`. Update it if the rule changes.
- Do not touch `lib/limiter.sh`. Raising `LIMIT` would loosen the plan.

## Not examined
- I read only the head of `logs/gateway.log` plus per-client status totals. I did not check the exact first-429 timestamps or per-minute request rates. The log is 262 KB and the code reading already explains the pattern.
- I did not run `bin/serve.sh`, so the reproduction above is untested.
