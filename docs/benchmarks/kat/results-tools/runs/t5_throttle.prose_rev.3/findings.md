# Findings

- **Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients (`customer-prod` and `customer-test`, `zeta-prod` and `zeta-staging`) share one bucket and one 10/min budget. The fix belongs in `bucket_of`. `LIMIT` should stay at 10.

## Observations
1. `lib/clientid.sh:5-6`
   ```
     id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')
     printf '%s' "${id%%-*}"
   ```
   `%%-*` removes the longest suffix starting at the first `-`. So `customer-prod` and `customer-test` both become `customer`. `zeta-prod` and `zeta-staging` both become `zeta`.
2. `lib/clientid.sh:1-3` gives the intent: "some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client." The stripping was added for SDK release suffixes, but it also merges legitimately different client ids. The log has `mobile-android` (`logs/gateway.log:9`) as a suffixed id. I have not checked whether a "release suffix" can be told apart from an environment name.
3. `lib/limiter.sh:3` is `LIMIT=10` and `lib/limiter.sh:4` is `WINDOW=60`. This matches the plan (10 per client per minute). The limiter is a fixed window keyed on the bucket, with `win=$(( $3 / WINDOW ))` at line 9. I found no bug in this logic. `lib/limiter.sh:2` says "(Ops asked whether 10 is too strict.)". Raising `LIMIT` would be the wrong fix.
4. `bin/serve.sh:11` is `bucket=$(bucket_of "$client")`. It is the only caller and passes the raw client id.
5. Log evidence, from `awk '/status=429/{n[$5]++}' logs/gateway.log`:
   - customer-prod 67
   - customer-test 45
   - zeta-prod 57
   - zeta-staging 63

   Only these four ids are throttled. The first 429s are at `logs/gateway.log:1528` (`client=customer-test ... status=429`) and `:1539` (`client=customer-prod`), both around ts 1796376330-1796376342. Other ids, such as `webapp` and `billing-svc`, have no dash-suffix collisions and showed no 429s in this count.
6. `logs/gateway.log:4` (`client=customer-prod`) and `:14` (`client=customer-test`) show the two customer environments interleaved. Together they exceed 10 per minute, though each is under 10 on its own. I did not count per-minute rates.
7. `zeta-prod` and `zeta-staging` are hit by the same collision. The reporter did not mention them, and the fix should cover them too.

## Hypotheses
- Cause (high confidence, not yet run): the dash-stripping merges `-prod`, `-test` and `-staging` ids into one bucket.
- To test, build a requests file with 6 lines `<ts> customer-prod` and 6 lines `<ts> customer-test` in the same minute. Run `sh bin/serve.sh file`. Expect 429s from the 11th request, though each client sent only 6.
- Fix direction: keep lowercasing, and make `bucket_of` collapse only real SDK release suffixes. Still check that `mobile-ios` and `mobile-android` should share one bucket, since the comment requires it. Options:
  - strip only a known suffix list (e.g. ios, android, and version-like tokens);
  - use a single prefix-to-bucket mapping.

  The suffix rule must not merge `-prod`, `-test` or `-staging`.
- Use a git log or blame check to see what changed on Tuesday. The repo has only one commit (`fb2dedd`), so it will not show this.

## Open questions
- Which suffixes are real SDK release suffixes? The log shows `mobile-android`, and I did not list every distinct client id. Run `awk '{print $5}' logs/gateway.log` and look at the unique values.
- Whether `mobile-ios` and `mobile-android` should share a bucket (the comment says yes) or be separate. The plan says "per client".
- Why this began on Tuesday. I did not find a change in the repo that explains it. It may be new traffic from the customer, or a deploy outside the repo.

## Where to look first
1. `lib/clientid.sh`: the fix location, `bucket_of`.
2. `bin/serve.sh` and `lib/limiter.sh`: only to verify the fix. Test with `sh bin/serve.sh <file>`. They should need no change.

## Not examined
- Most of `logs/gateway.log` (261 KB). I read only the first 15 lines, the first 12 429 lines, and per-client 429 counts. I did not check per-minute request rates or whether any non-colliding client was wrongly throttled.
- `.git` history beyond the single commit.
- I did not run `bin/serve.sh` to reproduce the collision. This was an investigation only.
