# Findings

**Summary:** The limiter itself (10/60 s fixed window) is fine. The cause is the client-id-to-bucket mapping in `lib/clientid.sh`: it cuts off everything after the first dash, so different clients (`customer-prod` and `customer-test`, `zeta-prod` and `zeta-staging`) end up in one bucket and use up a single 10/min allowance together. The fix belongs in `bucket_of`. LIMIT must stay 10.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` — removes everything from the first `-` onwards. So `customer-prod` and `customer-test` both become `customer`, and `zeta-prod` and `zeta-staging` both become `zeta`. `mobile-ios` and `mobile-android` also both become `mobile`.
2. `lib/clientid.sh:1-3` — the comment says the intent is to strip only an SDK "release suffix after a dash" (its example, `"mobile-ios" -> "mobile"`, is odd: ios is a platform, not a release). Whatever the intent, the code removes any dash suffix, including environment names.
3. `lib/limiter.sh:3` — `LIMIT=10`, `lib/limiter.sh:4` — `WINDOW=60`. This matches the plan. The window logic (`lib/limiter.sh:9-17`) looks correct.
4. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")` — the bucket comes only from `bucket_of`.
5. 429 counts per client in logs/gateway.log (awk over `status=429`): customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. **Every client that got 429s has a dash-suffixed id that shares its prefix with another client.** Clients that don't share a prefix (webapp, billing-svc, partner42) got no 429s.
6. Most requests per client in one 60 s window (logged requests of any status): customer-prod 14, customer-test 16, zeta-prod 11, zeta-staging 13, but also webapp 12, billing-svc 13, partner42 16, mobile-ios 13, mobile-android 14. Those last ones went over 10 and got **no** 429. So the logged gateway does not act exactly like `bin/serve.sh` (see open questions).

## Hypotheses
- Main cause (strongly supported): the prefix collision in `bucket_of`. Fix: stop truncating at the dash. At minimum keep known environment suffixes. The simplest and safest option is to bucket by the full lower-cased id (`printf '%s' "$id"`). If release suffixes really need stripping, strip only a pattern that looks like a version (e.g. `-v1.2.3` / `-[0-9]*`), never any dash suffix.
- How to test: write a requests file (`<ts> <client>` per line), for example 10 `customer-prod` and 10 `customer-test` in the same minute. Then run `sh bin/serve.sh file`. Today it gives 429s; after the fix it should give twenty 200s. Also check that 11 requests from one client in a minute still give a 429 (the limiter is no looser).

## Open questions
- Is a "release suffix" actually a real thing? The README might say; I didn't read it closely. Should mobile-ios and mobile-android share a bucket?
- Why did webapp, billing-svc, partner42 and mobile-* go over 10 per window in the log without any 429? Maybe the log includes retries, the production windows are aligned differently, or the deployed limiter differs. This doesn't change the fix, but don't treat the log as an exact replay oracle.
- "Since Tuesday": the git history has only one commit, so I couldn't find the change that caused it.

## Where to look first
- `lib/clientid.sh` — the fix goes here.
- `README.md` — check what it says about client ids and suffixes before choosing the exact stripping rule.

## Not examined
- I didn't read `README.md` closely, and I didn't analyse the log beyond the awk aggregates above. There is no repro.sh or test suite in the repo.
