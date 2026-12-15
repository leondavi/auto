# Findings: excess HTTP 429s

**Summary:** The limiter is fine. The bug is in how a client id is turned into a bucket name: everything after the first dash is cut off. So different clients that share a prefix (customer-prod and customer-test; zeta-prod and zeta-staging) end up sharing one 10/min bucket. Fix this in `lib/clientid.sh`. Leave `LIMIT` alone.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`. `%%-*` deletes everything from the **first** dash onward, so `customer-prod` and `customer-test` both become `customer`, `zeta-prod` and `zeta-staging` both become `zeta`, and `billing-svc` becomes `billing`.
2. `lib/clientid.sh:2-3` — `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The stated aim was to strip SDK suffixes, but the code strips any suffix after a dash, including environment names.
3. In logs/gateway.log, the only clients that got 429s are the ones whose prefix is shared with another client: customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. Clients with no dash (webapp, partner42) and billing-svc (alone in its bucket) got no 429s. mobile-ios and mobile-android share the `mobile` bucket and still got none. Counts come from an awk tally of client= and status= on the req= lines.
4. `lib/limiter.sh:3` — `LIMIT=10`. This matches the plan. The fixed-window logic at lines 7-18 looks correct.
5. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")`. This is the only place `bucket_of` is used.

## Hypotheses
- Sharing a bucket halves the effective limit for each environment, which explains why both environments were cut off at the same moment. To test: write a requests file with 6 `customer-prod` and 6 `customer-test` requests in the same minute and run `sh bin/serve.sh file`. Today the last 2 should come back 429; after the fix, all 12 should be 200.
- Fix options:
  - (a) Bucket = lowercased full id, with no stripping.
  - (b) Strip only known SDK suffixes such as `-ios` and `-android`.

  The comment asks for (b), so that mobile-ios and mobile-android stay one client. Don't strip arbitrary suffixes like -prod, -test or -svc. Lowercasing (line 5) should stay.

## Open questions
- Which SDK suffixes are real? The only examples in the log are mobile-ios and mobile-android. Should mobile-* count as one client under the plan? The comment says yes.
- "Since Tuesday" suggests a recent change, but git history has a single commit, so I couldn't confirm what changed.

## Where to look first
- `lib/clientid.sh`: the bug, and where the fix belongs.
- `bin/serve.sh`: use it to check the fix.

## Not examined
- I didn't replay the log through serve.sh. The log isn't in serve.sh's input format, so it would need converting to `<ts> <client>` lines first.
