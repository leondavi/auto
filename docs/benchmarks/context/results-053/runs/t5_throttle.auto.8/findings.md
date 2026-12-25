# Findings: excess HTTP 429s

**Summary:** The limiter (10/60 s) is fine. The client-id → bucket mapping in `lib/clientid.sh` cuts off everything after the first dash, so different clients that share a prefix (customer-prod + customer-test, zeta-prod + zeta-staging, mobile-ios + mobile-android, billing-svc → "billing") all use **one** bucket and share one limit of 10. Fix it in `bucket_of`. Don't change LIMIT.

## Observations
1. `lib/clientid.sh:6` `  printf '%s' "${id%%-*}"`: `%%-*` removes everything from the **first** dash on, so the whole environment/client name is lost. The intent, per the comment at `lib/clientid.sh:2-3` (`# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.`), was only to remove an SDK *release suffix*. The comment's own example is wrong too: mobile-ios and mobile-android are different clients.
2. `lib/limiter.sh:3` `LIMIT=10` and `lib/limiter.sh:9` `  win=$(( $3 / WINDOW ))`: a correct fixed-window limiter, keyed by bucket (`f="$1/$2"`, line 8). Leave it alone.
3. `bin/serve.sh:11` `  bucket=$(bucket_of "$client")`: the only call site. Usage: `sh bin/serve.sh <file of "ts client" lines>`.
4. 429s by client in logs/gateway.log (computed with awk): only the dashed clients with sibling ids get 429s: customer-prod 67/316, customer-test 45/264, zeta-prod 57/302, zeta-staging 63/302. webapp, partner42, billing-svc, mobile-ios and mobile-android get 0. The first 429 is at `logs/gateway.log:1528` `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`. Before about line 1500 there are no 429s at all, even where single clients go over 10/min (e.g. partner42 has 16 in one minute). That suggests the faulty limiter/bucketing went live during this log (the "since Tuesday" change).
5. Peak requests per minute: per id, customer-prod 14 and customer-test 16; per dash-prefix, "customer" 20 and "zeta" 21. Both customer environments are throttled in the same windows because they share one counter.

## Hypotheses
- Cause (very likely): the prefix collapsing at clientid.sh:6. Fix: keep the full lowercased id as the bucket (`printf '%s' "$id"`). If the release-suffix stripping really is needed, strip only a version-looking suffix (for example a trailing `-v?[0-9][0-9.]*`) and never a name segment. Update the comment as well.
- Test: build a requests file from the log (`awk '/client=/{for(i=1;i<=NF;i++)if($i~/^client=/)print $1, substr($i,8)}' logs/gateway.log`). The next agent will need a writable place for it inside the repo, or can pipe a small hand-written file. Run `sh bin/serve.sh file` before and after the fix. Also check that customer-prod and customer-test each get their own 10/min, that 11 requests from one id in one minute still give one 429, and that `Customer-Prod` == `customer-prod`.

## Open questions
- Not settled: the log shows mobile-android (14/min) and billing-svc (12/min) going over 10 after line 1500 with **no** 429s. That doesn't match this repo's limiter exactly. Maybe production differs, or those clients are exempt or logged differently. Real SDK release-suffix formats are unknown. No examples appear in the log, where every id has the form name or name-env.

## Where to look first
- `lib/clientid.sh` (the bug, a one-line fix).
- `lib/limiter.sh` (only to confirm it needs no change).
- README.md (not read; may describe the id format or the suffix rule).

## Not examined
- README.md and git history (only one commit). I didn't run serve.sh, because I wasn't allowed to write a requests file.
