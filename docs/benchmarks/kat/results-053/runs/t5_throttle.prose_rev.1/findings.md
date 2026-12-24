# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` truncates every client id at its first dash, so distinct clients (`customer-prod`/`customer-test`, `zeta-prod`/`zeta-staging`) share one bucket and one 10/min budget. The fix belongs in `lib/clientid.sh`, and `LIMIT=10` should stay as it is. I did not run `bin/serve.sh`, and the log does not fully match the repo code (see Open questions).

## Observations

1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   - `%%-*` removes everything from the first `-`. `customer-prod` and `customer-test` both become `customer`, and `zeta-prod` and `zeta-staging` both become `zeta`.
   - The header comment at `lib/clientid.sh:1-3` states the intent: "some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client". That rule is applied to every id, so it also merges clients whose dash part is an environment name.
   - `lib/clientid.sh:5` lowercases the id (`tr 'A-Z' 'a-z'`). That case-insensitivity is intended and should be kept.
2. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`
   - The limiter is keyed on `bucket_of`'s output, not on the raw client id.
   - `bin/serve.sh:12` prints 200 or 429 from `allow`.
3. `lib/limiter.sh:3,17`: `LIMIT=10` and `  [ "$count" -le "$LIMIT" ]`
   - This is a fixed 60-second window, with `win=$(( $3 / WINDOW ))` at line 9.
   - The logic looks correct, so I found nothing wrong in the limiter itself.
   - The comment at `lib/limiter.sh:2` records that Ops asked whether 10 is too strict. It is the plan's number, so don't change it.
4. `logs/gateway.log` (about 2,500 request lines, one per `req=NNNNNN`). I counted per-client requests and 429s with awk:

   | client | requests | 429s |
   |---|---|---|
   | customer-prod | 316 | 67 |
   | customer-test | 264 | 45 |
   | zeta-prod | 302 | 57 |
   | zeta-staging | 302 | 63 |
   | mobile-android | 291 | 0 |
   | mobile-ios | 270 | 0 |
   | billing-svc | 318 | 0 |
   | partner42 | 268 | 0 |
   | webapp | 269 | 0 |

   - Every 429 in the log belongs to a client that shares its first dash segment with another client (`customer-*` and `zeta-*`). This fits the shared bucket.
   - Example line: `logs/gateway.log:1`: `1796374801 INFO  gateway req=000000 client=zeta-staging path=/v2/orders status=200 latency_ms=126`
   - To find the 429 lines, search the log for `status=429`.

## Hypotheses

- **Cause (high confidence from the code, not run):** the first-dash truncation in `bucket_of` merges per-environment clients, so a pair like `customer-prod` + `customer-test` shares one 10/min bucket. That explains why both environments get cut off at the same time.
- **Test:** build a requests file (`<unix-seconds> <client-id>` per line) with 6 lines of `customer-prod` and 6 of `customer-test` inside one minute. Run `sh bin/serve.sh file`. Expect 429s on the 11th and 12th lines, where per-client buckets should give all 200.
- **Fix design:** `mobile-ios` and `mobile-android` (and similar) are documented as one client, while `customer-prod` and `customer-test` must be separate. A blanket "strip the dash suffix" rule cannot do both.
  - Either strip only a known release-suffix pattern, or key the bucket on the full lowercased id and keep an explicit alias or merge list for the SDK suffix case.
  - Check how Ops or SDKs actually name the suffixes before choosing. Do not strip environment names such as prod, test or staging.
- **Constraint:** keep `LIMIT=10` and `WINDOW=60`. The fix must not loosen the limit.

## Open questions

- Which suffixes are genuine "release suffixes" that must still merge? The only example in the repo is `mobile-ios` -> `mobile`, and the log also has `mobile-android`.
  - Per-minute counts in the log: `mobile-ios` alone reaches 13 in one minute and `mobile-android` reaches 14, with 0 429s logged.
  - Combined `mobile-*` traffic reaches 19 per minute.
  - So whether ios and android should share a budget is unclear. Please settle it, or document the choice.
- The log does not match what this repo's code would produce.
  - `webapp`, `billing-svc` and `partner42` exceed 10 requests in a minute (for example `partner42` reaches 16, `billing-svc` 13) but show no 429s.
  - `mobile-*` also shows 0 429s despite the merged count.
  - These clients have no dash, or are in the mobile group. The production gateway may therefore differ from this replay tool, or the log may not come from the same limiter.
  - I did not resolve this. Don't assume the replay reproduces the log exactly.
- "Since Tuesday": I did not check `git log` for when `clientid.sh` changed. The repo has a single commit, `5460124`.

## Where to look first

1. `lib/clientid.sh` (7 lines): the bug and the fix location.
2. `bin/serve.sh`: shows how the bucket is used, and is the way to reproduce and verify.
3. `lib/limiter.sh`: only to confirm it stays unchanged.

## Not examined

- I did not run `bin/serve.sh` or any repro. Everything above comes from reading the code and counting log lines with awk.
- I did not read the log line by line, and I did not check timestamps for the "this morning" cutoff time.
- The README is brief and says nothing more about client ids.
