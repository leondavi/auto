# Findings: spurious 429s for customer-prod / customer-test

## Summary

The limiter is not too strict. `LIMIT=10` per 60 s matches the plan. The cause is in client-id bucketing: `bucket_of` strips everything after the first dash, so `customer-prod` and `customer-test` share one bucket (`customer`), and their combined traffic is counted against a single 10/min limit. The same happens to `zeta-prod` and `zeta-staging` (bucket `zeta`). The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **Bucketing strips the dash suffix.** `lib/clientid.sh:5-6`:
   - `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   - `  printf '%s' "${id%%-*}"`

   The comment at `lib/clientid.sh:1-3` says the suffix stripping is meant for SDK release suffixes ("mobile-ios" -> "mobile"). It applies equally to environment suffixes such as `-prod` and `-test`, which are separate clients under the plan.

2. **The limiter is correct for one bucket.** `lib/limiter.sh:2-3`:
   - `# The plan says 10 per client per minute. (Ops asked whether 10 is too strict.)`
   - `LIMIT=10`

   `allow()` at `lib/limiter.sh:7-18` is a fixed 60 s window keyed by bucket. It does what it says; the problem is which key it is given.

3. **The log shows the collapse directly.** Limiter DEBUG lines report bucket names, not client ids. `logs/gateway.log:1529`:
   - `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`

   The first 429 in the log is `logs/gateway.log:1528`:
   - `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`

   Other bucket counts climb past 10 in the same window (`logs/gateway.log:1534`: `bucket=zeta ... count=19 limit=10`), with no sign of the issue on other clients.

4. **Both customer environments are affected, and so are zeta environments.** Grep for `status=429` finds 232 throttled lines. Among them, `client=customer-prod` and `client=customer-test` appear in both 429 entries and in the same bucket. Sample 429 lines for `customer-prod` and `customer-test` include `logs/gateway.log:1539`, `1547`, `1550`, `1562`, `1569`. `zeta-prod` and `zeta-staging` show the same pattern (`logs/gateway.log:1533`, `1564`).

5. **Clients with no dash are unaffected.** `webapp`, `billing-svc` (bucket `billing`), `mobile-android` (bucket `mobile`) get no `bucket=...count>10` lines. A grep for `DEBUG limiter bucket=(webapp|billing|mobile)` with `count>=11` returned 0 matches. Note that `billing-svc` and `mobile-android` do have dashes, so they are only unaffected because no second client in their bucket sends traffic.

6. **README is silent on suffix handling.** `README.md:6-7` describes `lib/clientid.sh` only as turning "the client id a request carries into the limiter's bucket name." It says nothing about stripping suffixes.

## Hypotheses

- **H1 (primary):** Stripping at the first dash in `bucket_of` (`lib/clientid.sh:6`) merges distinct environments into one bucket. Test: change `bucket_of` to lowercase only and keep the full id, then rerun `sh bin/serve.sh <requests-file>` on a file with interleaved `customer-prod`/`customer-test` requests. Expect each client to get 10 before any 429. Sanity check: a single `customer-prod` stream of 10 per minute should still return 200 for all 10 and 429 for the 11th.
- **H2 (open):** The SDK suffix stripping was added for a reason (e.g., `mobile-ios` vs `mobile-android`, both meant to be one client). Any fix needs to keep the stated intent for SDK release suffixes while not merging environments. A fix that only special-cases `-prod`/`-test` would be fragile. This is a design question for the fixing agent.
- **H3 (unverified):** The "since Tuesday" timing suggests a recent change to `lib/clientid.sh`. I could not confirm this (see Not examined).

## Open questions

- Which client ids should share a bucket? The current rule merges everything before the first dash. The fix needs an agreed rule (e.g., strip only known SDK suffixes, or keep the full id). I could not find a list of SDK suffixes in the repo.
- Was `bucket_of` changed on Tuesday? I could not read git history (see Not examined).
- Is there any test suite? None was found in the repo listing.

## Where to look first

1. `lib/clientid.sh:4-7`: the `bucket_of` function. The bug is at line 6 (`printf '%s' "${id%%-*}"`).
2. `lib/limiter.sh:3`: `LIMIT=10`. Do not change this; the limit is correct.
3. `logs/gateway.log:1528-1534`: first throttled requests and the bucket counts that show the collapse.
4. `bin/serve.sh:9-12`: the replay loop that calls `bucket_of` then `allow`. Use this as the test harness.

## Not examined

- **Git history.** My attempt to run `git log -p --follow -- lib/clientid.sh` was refused because it needs approval. I did not work around the refusal. This means I could not check when `bucket_of` was introduced and whether it matches the "since Tuesday" report.
- **Full log.** I sampled the 429 lines and DEBUG bucket lines with grep. I did not read all 262 KB, and did not verify every throttled request.
- **Gateway code outside `lib/` and `bin/`.** The log comes from a gateway process; the repo only has the replay harness (`bin/serve.sh`) and two libs. I did not check whether the live gateway uses the same `bucket_of`.
- **Plan documents.** I did not look for a plan or config file that might define per-environment limits. The task states 10 per client per minute.
