# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients that share a prefix (`customer-prod`/`customer-test`, `zeta-prod`/`zeta-staging`) share one bucket and one 10/min budget. The fix belongs in `lib/clientid.sh`, not in `LIMIT`. I did not run `repro.sh` or `bin/serve.sh`; the conclusion comes from reading the code and the log.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`. It drops everything from the first `-`, so `customer-prod` and `customer-test` both become `customer`. The comment at `lib/clientid.sh:1-3` says the intent was to fold release suffixes: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client.`
2. `lib/clientid.sh:5`: `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`. Lowercasing is correct and should stay.
3. `lib/limiter.sh:3-4`: `LIMIT=10` and `WINDOW=60`. This is a fixed window, count per bucket, and it matches the plan. `lib/limiter.sh:13` resets the count when the window changes. I saw no bug there, so it should not be loosened.
4. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`. The bucket comes only from `bucket_of`.
5. `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`. The limiter debug line shows the bucket name `customer`, not a real client id. The first 429 in the log is at line 1528 (ts 1796376330), for `client=customer-test`.
6. The DEBUG `limiter bucket=` lines only appear on throttled requests. By my awk count there are 120 for `zeta` and 112 for `customer`, and none for any other bucket.
7. 429s per client id in the log are customer-prod 67, customer-test 45, zeta-prod 57 and zeta-staging 63. Every other client has zero 429s: webapp, billing-svc, partner42, mobile-ios, mobile-android.
8. Clients in the log (about 270-320 requests each): partner42, billing-svc, mobile-android, mobile-ios, webapp, zeta-prod, zeta-staging, customer-prod, customer-test. The `customer-*` and `zeta-*` pairs are the two sets of environments that collide.
9. `git log` has a single commit (8547c65), so history does not show when the collapsing was introduced. I did not establish why it started "Tuesday".

## Hypotheses
- **Proven by reading:** shared buckets cause the over-throttling. Test by replaying a file of 6 `customer-prod` and 6 `customer-test` requests in the same minute through `sh bin/serve.sh <file>`. It should give 429 on the 11th request overall, although each client sent only 6. Each client alone would never be throttled.
- **Unproven, the likely design question:** `mobile-ios` and `mobile-android` also collapse into `mobile`. The README and comment say suffixes like `-ios` are one client, so that may be intended. Only the log can't show it, because `mobile` never hits the limit.
- **Possible fix:** key the bucket on the full lowercased id, and fold only known release suffixes if they are really needed. The next agent must decide this with whoever owns the SDK suffix format. For example, strip a trailing `-<digits/version>` pattern rather than any dash segment. The log shows no such suffix in use, since every client id appears exactly as listed in item 8.

## Open questions
- Which suffixes do SDKs actually send? The code comment gives only `mobile-ios`, and the log has no versioned ids. Is `mobile-ios` meant to share a budget with `mobile-android`?
- Why did this begin on Tuesday? Perhaps the traffic mix changed, or a client was onboarded. Git has only one commit.
- Does "per client" mean per full id (customer-prod and customer-test separate)? The report implies yes.

## Where to look first
- `lib/clientid.sh`: the faulty line is 6.
- `lib/limiter.sh`: only to confirm that no change is needed. Do not raise `LIMIT`.
- `bin/serve.sh`: the replay harness for testing a fix.

## Not examined
- `repro.sh` is mentioned as an allowed command but does not exist in the repo.
- I read `logs/gateway.log` only by aggregate counts and spot checks (first lines, the first 429), not line by line. I did not check latency or upstream health lines.
- I did not check timing within windows. The counts of 11-19 in the DEBUG lines are consistent with merged buckets, but I did not recompute them per window.
