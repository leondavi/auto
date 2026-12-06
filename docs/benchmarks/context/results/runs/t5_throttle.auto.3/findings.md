# Findings: excess HTTP 429s

**Summary:** The limiter itself (10/60 s fixed window) is correct. The cause is the bucket-key function: `bucket_of` cuts the client id at the **first dash**, so different clients that share a prefix share one bucket and one 10/min budget. For example, `customer-prod` and `customer-test` both map to `customer`, and `zeta-prod` and `zeta-staging` both map to `zeta`. Fix `lib/clientid.sh`, not `LIMIT`.

## Observations
1. `lib/clientid.sh:7`: `  printf '%s' "${id%%-*}"`. `%%-*` drops everything from the first `-` onward. Any hyphenated id loses its suffix.
2. `lib/clientid.sh:1-3`: the comment shows the intent: `# The limiter's bucket for a client id. Ids are case-insensitive, and some` / `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The intent is to strip a *release suffix* only. The code strips any suffix.
3. The log shows the merged buckets directly:
   - `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   - `logs/gateway.log:1534`: `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`
   - The first 429s are at `logs/gateway.log:1528` (`... client=customer-test path=/v2/items status=429 latency_ms=43`) and `logs/gateway.log:1539` (`... client=customer-prod path=/v2/items status=429 latency_ms=21`): both environments are cut off in the same window, which matches the customer's report.
4. 429 counts per client (from awk over the log): customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. No other client got a 429. `webapp` and `partner42` have no dash and are never throttled. `billing-svc` (→`billing`) and the pair `mobile-ios`/`mobile-android` (→`mobile`) are also truncated or merged. They got no 429s this morning, presumably because their combined rate stayed under 10/min.
5. `lib/limiter.sh:3-4`: `LIMIT=10` / `WINDOW=60`. These match the plan. The limiter logic in `lib/limiter.sh:7-17` looks correct, with one file per bucket and a fixed window. Do not change them.
6. `bin/serve.sh:10`: `  bucket=$(bucket_of "$client")` is the only caller. Replay a test file with `sh bin/serve.sh <file>` (lines: `<unix-seconds> <client-id>`).
7. The repo has one commit, so git history cannot show what changed on Tuesday.

## Hypotheses
- Confirmed by the log's DEBUG lines and the code: the first-dash truncation merges distinct clients. To test, replay 6 requests each for `customer-prod` and `customer-test` within one minute. Currently some return 429. After the fix, all 12 should return 200, and 11 requests from a single id must still produce one 429.

## Open questions
- What exactly is a "release suffix"? The comment's example `mobile-ios -> mobile` is itself suspect: ios and android look like different clients, not releases. The likely right fix is to strip only a version-like suffix (e.g. `-v2`, `-1.4.3`, `-<digits/dots>`), for example `case "$id" in *-[vV0-9]*)` with a check that the rest is numeric. Otherwise keep the full lowercased id. No release-suffixed ids appear in this morning's log, so the exact format is unknown. Check with the requester whether `mobile-ios`/`mobile-android` should be one client.
- Why "since Tuesday"? Probably a deploy of `clientid.sh`; git history can't confirm this.

## Where to look first
- `lib/clientid.sh` (the bug, 7 lines).
- `bin/serve.sh` (use it to replay a test file and check the fix).

## Not examined
- I wrote no replay test file because I was not allowed to create files other than this one. I did not run `bin/serve.sh`.
