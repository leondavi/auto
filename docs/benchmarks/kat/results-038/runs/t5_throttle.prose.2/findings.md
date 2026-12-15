# Findings: t5_throttle (429s far above plan)

## Summary
The limiter (`LIMIT=10` per 60 s window) is correct per plan. The real cause is in the bucket-name function: `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct environments such as `customer-prod` and `customer-test` collapse into one bucket (`customer`) and share a single 10-per-minute quota. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`. Nothing has been changed in the repo.

## Observations

1. **Root cause: dash-suffix stripping merges environments into one bucket.**
   `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   `%%-*` removes the longest suffix starting at the first `-`. So `customer-prod` -> `customer`, `customer-test` -> `customer`.
   The comment at `lib/clientid.sh:2-3` states the intent: `some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client.` The code applies that rule to every dash, not just release suffixes.

2. **The limiter itself is not the problem.**
   `lib/limiter.sh:3`: `LIMIT=10`, `lib/limiter.sh:4`: `WINDOW=60`. These match the plan (10 per client per minute). `lib/limiter.sh:9-17` is a plain fixed-window counter keyed by `$1/$2`; it does nothing client-specific beyond the bucket name. Changing `LIMIT` would loosen the limit and is not the fix.

3. **Caller wiring.**
   `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`, then `bin/serve.sh:12`: `  if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`.
   Each request's client id goes through `bucket_of` before `allow`, so the collapse applies to every request.

4. **Log evidence: both customer environments are throttled together.**
   `logs/gateway.log` has 237 lines with `status=429`, of which 112 are `client=customer-prod|customer-test` (pattern `client=customer-(prod|test) path=\S+ status=429`).
   Example, `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   Example, `logs/gateway.log:1539`: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   Both 429s fall in the same few seconds, consistent with one shared bucket.

5. **Same collapse hits other clients in the log.**
   `zeta-prod` and `zeta-staging` share bucket `zeta`: 120 of their requests are 429 (`client=zeta-(prod|staging) path=\S+ status=429`).
   Example, `logs/gateway.log:1533`: `1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`
   Example, `logs/gateway.log:1564`: `1796376358 WARN  gateway req=001540 client=zeta-prod path=/v2/items status=429 latency_ms=118`
   Single-dash clients (`webapp`, `billing-svc`, `mobile-android`) have 0 429s in the log. Note `billing-svc` and `mobile-android` are also dashed; their 0 count suggests low traffic, not a clean bill of health.

6. **Log format differs from the replay format.** The log has the form `<ts> <LEVEL> gateway req=<n> client=<id> path=<p> status=<s> latency_ms=<ms>`. `bin/serve.sh` reads `<unix-seconds> <client-id>` per line. The next agent needs a conversion step (or a hand-built requests file) to replay the log through `serve.sh`.

7. **Docs agree with the code.** `README.md:6-7` describes `lib/clientid.sh` as turning the client id into the bucket name. The README does not mention the dash rule, so the README itself does not document the collapse.

## Hypotheses
- H1 (main): Stripping at any dash is the cause. Customer-prod and customer-test (and zeta-prod and zeta-staging) share one 10/min bucket, so the effective limit per customer is 10/min across all environments. Test: replay the log with `bucket_of` as-is and confirm that 429s appear for the customer and zeta environments. Then change `bucket_of` (e.g., strip only a known release-suffix pattern) and confirm customer-prod and customer-test get separate buckets, each allowing 10/min.
- H2 (less likely): Some other dashed client IDs legitimately need merging (e.g., `mobile-ios` and `mobile-android` should share `mobile`). The fix must keep that behaviour, so it should not simply drop the stripping. Test: list all distinct dashed client IDs in the log and decide which suffixes are release/platform suffixes versus environments.

## Open questions
- Which suffixes are release/platform suffixes (to merge) versus environments (to keep separate)? The log alone does not settle this. Options: merge only known platform suffixes (`ios`, `android`), or keep the full id and merge only when the suffix looks like a version (digits/semver).
- "Since Tuesday": there is only one commit (`02396f4 task t5_throttle`), so git history cannot show when `clientid.sh` changed. Not confirmed whether the dash rule is new or long-standing.
- Whether the plan's "per client" means per full client id (customer-prod and customer-test are separate clients) is assumed here, not confirmed from the plan.
- Whether the limiter's replay output matches the gateway's logged 429s exactly. Not verified; I did not replay the log.

## Where to look first
1. `lib/clientid.sh:4-7` (`bucket_of`): the fix location. Line 6 is the stripping.
2. `lib/clientid.sh:1-3`: the comment documenting the intended release-suffix rule. The fix must keep the `mobile-ios` -> `mobile` case working.
3. `bin/serve.sh:9-12`: the replay loop; use it to check the fix against a requests file built from the log.
4. `lib/limiter.sh:3`: `LIMIT=10`. Do not change it; the fix must not loosen the limit.
5. `logs/gateway.log:1528-1570`: a representative burst of 429s for customer-test/prod and zeta-*.

## Not examined
- I did not replay the log through `bin/serve.sh`. A conversion to the `<ts> <client>` format is needed first, and I did not build it (the read-only constraints made it awkward, and it is the next agent's job).
- I did not parse the log to check per-minute counts for each client to confirm the 10/min limit was exceeded for each environment alone. The counts above are raw 429 totals.
- I did not inspect the other 2000+ log lines in detail beyond grep counts and sampled lines.
- I did not check `.git` history beyond the single commit.
