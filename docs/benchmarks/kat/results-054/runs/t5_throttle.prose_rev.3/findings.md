# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients (`customer-prod`/`customer-test`, `zeta-prod`/`zeta-staging`) share one bucket and one 10/min budget. The fix belongs in `lib/clientid.sh`; leave `LIMIT=10` alone.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"` — `%%-*` removes the longest suffix starting at the first `-`. So `customer-prod` and `customer-test` both become `customer`, and `zeta-prod` and `zeta-staging` both become `zeta`.
2. `lib/clientid.sh:1-3` (the comment gives the intent): `# The limiter's bucket for a client id. Ids are case-insensitive, and some` / `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The intent was to merge release-suffix variants such as `mobile-ios`. The implementation drops every dash suffix, including meaningful environment names.
3. `lib/limiter.sh:3`: `LIMIT=10`. Together with `lib/limiter.sh:4` `WINDOW=60`, this matches the plan (10 per client per minute). The window logic (`lib/limiter.sh:9-17`) looks correct for one bucket.
4. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`. The bucket name is the only thing passed to `allow`, so the merging happens entirely in `bucket_of`.
5. `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`. The 429 on the line above (1528) is for `client=customer-test`. The DEBUG line shows bucket `customer`, not `customer-test`. Line 1533-1534 shows the same for `zeta-staging`, with bucket `zeta` at count=19. Lines 1539-1540 show `customer-prod` also in bucket `customer`, count=12.
6. Count of 429s per client in the log (awk over `status=429`): customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. Only those four clients are throttled. Clients without a dash in the id (e.g. `webapp`) have no 429s. I did not check `billing-svc` and `mobile-*` in detail. The DEBUG-line check for count>10 printed nothing, probably because I picked the wrong awk field. I did not go back to fix it.
7. This explains why "both environments were cut off at the same time": they share the `customer` counter, so whichever fills the budget throttles both.

## Hypotheses
- Cause (high confidence): the first-dash stripping in `bucket_of`. To test, run `sh bin/serve.sh <file>` with 6 requests from `customer-prod` and 6 from `customer-test` in one minute. The current code gives 429 on requests 11 and 12. Correct behavior is all 200.
- The "started Tuesday" detail suggests `clientid.sh` changed recently or `customer-*` ids began being used. The repo has one commit (`1b70d9c`), so history cannot confirm this.

## Open questions
- Which suffixes are release suffixes to merge, and which are environments to keep separate? The log shows `mobile-android`, `mobile-ios`-style ids, `billing-svc`, `zeta-prod`, `zeta-staging`. There is no list in the repo. Check whether `mobile-android` and `mobile-ios` should be separate clients. A conservative fix is to stop stripping at all, apart from lowercasing. If release suffixes must still merge, strip only a recognizable release pattern (e.g. a trailing version or known SDK suffix), not any dash. This needs a decision, or a look at real SDK id formats.
- The log has no explicit "release suffix" example, so I could not confirm what real SDK ids look like. Grep the log for client ids with digits or `v` to check.

## Where to look first
- `lib/clientid.sh:6`: the bug and the place for the fix.
- `bin/serve.sh` and `lib/limiter.sh`: only to verify with a repro. No change is needed there.
- `logs/gateway.log`: use `client=` values to build a test input of `<ts> <client>` lines.

## Not examined
- The full list of distinct client ids in the log (the output was too large, and I did not rerun it with a better awk).
- Git history beyond the single commit, and anything about the Tuesday change.
- Whether upstream/other components (outside this repo) set the client id.
