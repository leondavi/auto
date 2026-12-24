# Findings

**Summary:** The limiter itself is fine at 10/min. The bug is the bucket key: `bucket_of` cuts the id at the *first* dash, so different clients like `customer-prod` and `customer-test` (and `zeta-prod`/`zeta-staging`) end up in one bucket and share one 10/min allowance. The fix belongs in `lib/clientid.sh`. No files were changed.

## Observations
1. `lib/clientid.sh:6` `  printf '%s' "${id%%-*}"`: `%%-*` drops everything from the first dash on, so `customer-prod` and `customer-test` both become `customer`.
2. `lib/clientid.sh:2-3` say the intent is to drop only an SDK *release suffix*: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.`
3. Counting `status=429` per client in logs/gateway.log (awk): customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. **No other client got a 429**, even though billing-svc (318 reqs), mobile-android (291) and mobile-ios (270) sent about as many requests. The only throttled clients are those whose dash-prefix is shared by two environments.
4. `lib/limiter.sh:3` `LIMIT=10` and the fixed-window logic (`lib/limiter.sh:7-18`) look correct. Do not touch them.
5. `bin/serve.sh:11` `  bucket=$(bucket_of "$client")` is the only caller. Usage: `sh bin/serve.sh <file of "ts client" lines>`.

## Hypotheses
- Root cause (very likely): over-broad suffix stripping in `bucket_of`. Fix it by stripping only known SDK/release suffixes, or by not stripping at all and keeping the full lowercased id. Note the comment's example: `mobile-ios`/`mobile-android` are supposed to merge into `mobile`. Test it by building a requests file from the log (`awk '{for(i=1;i<=NF;i++)if($i~/^client=/){sub("client=","",$i);print $1,$i}}' logs/gateway.log`) and running it through `bin/serve.sh` before and after the fix. After the fix, customer-*/zeta-* should be throttled only when a single env goes over 10/min.

## Open questions
- What exactly counts as a "release suffix" (an allowlist like `ios|android`, a version pattern, the last segment only)? The comment is ambiguous. A minimal safe fix is to strip only the known SDK platform suffixes and keep the full id otherwise.
- I didn't check the "since Tuesday" timing (git history has a single commit).

## Where to look first
- `lib/clientid.sh` has the bug.
- `bin/serve.sh` is the replay harness for checking the fix.

## Not examined
- I didn't run the replay to measure how many 429s go away per window; I only counted from the log.
