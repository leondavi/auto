# Findings

## Summary
The 429s are not from the limiter being too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so `customer-prod` and `customer-test` (and `zeta-prod` / `zeta-staging`) are counted in one shared bucket (`customer`, `zeta`) against the 10/min limit. The fix belongs in `lib/clientid.sh` (the bucket mapping), not in `lib/limiter.sh`. I did not modify any file and did not run `bin/serve.sh` (see Not examined).

## Observations (most important first)

1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`
   Parameter expansion `${id%%-*}` removes the longest suffix starting at the first `-`. So `customer-prod` -> `customer`, `customer-test` -> `customer`, `zeta-staging` -> `zeta`, `zeta-prod` -> `zeta`, `mobile-ios` -> `mobile`, `mobile-android` -> `mobile`, `billing-svc` -> `billing`.

2. `lib/clientid.sh:1-3` — comment: `# The limiter's bucket for a client id. Ids are case-insensitive, and some` / `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.`
   The intent is to fold release suffixes, but the code folds any suffix, including environment names (`prod`, `test`, `staging`), which are distinct clients per the report.

3. `lib/clientid.sh:5` — `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   Lowercasing is fine; not the cause.

4. `logs/gateway.log:1528-1529` (WARN and DEBUG pair):
   `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   The limiter reports `bucket=customer`, shared by a `customer-test` request. Same bucket for `customer-prod`:
   `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21` / `1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10` (line 1539-1540).

5. `logs/gateway.log` (zeta case) — `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10` (line 1534), paired with `client=zeta-staging` 429 at line 1533. `zeta-prod` 429s at lines 1564-1567 also land in `bucket=zeta`. Same root cause for a second client family.

6. `lib/limiter.sh:3-4` — `LIMIT=10` / `WINDOW=60`. Matches the plan (10 per client per minute). Do not loosen.

7. `lib/limiter.sh:13` — `    [ "$w" = "$win" ] && count=$c` and `lib/limiter.sh:15-17` — `count=$((count + 1))` / `echo "$win $count" > "$f"` / `[ "$count" -le "$LIMIT" ]`.
   The counter is incremented and written before the check, so rejected requests keep counting in the window. This is a fixed-window design detail. It is probably not the reported cause, but it means a client that retries over the limit keeps inflating its own count. Worth noting, not changing unless the fix requires it.

8. `bin/serve.sh:9-12` — each line `read -r ts client`, `bucket=$(bucket_of "$client")`, `allow "$state" "$bucket" "$ts"`. The bucket is computed from the raw client id, so changing `bucket_of` fixes the replay path. The real gateway path is not in this repo (see Open questions).

9. `README.md:6-7` — documents `lib/clientid.sh` as "turns the client id a request carries into the limiter's bucket name", so the mapping is the intended single point.

10. Log client ids seen (this morning): `zeta-staging`, `zeta-prod`, `webapp`, `customer-prod`, `customer-test`, `billing-svc`, `mobile-ios`, `mobile-android`, `partner42`. A grep for version-like suffixes (`-v1`, `-1.2`, `-rc`, `-beta`, `-sdk`, capitalized suffix) in `client=` fields found no matches, so no release-suffix example exists in this log to test against.

## Hypotheses
- **Primary (strong):** `bucket_of` merges environment-distinct clients into one bucket, so the shared bucket fills with traffic from two clients and trips the 10/min limit. Evidence: observations 1, 4, 5.
- **Test:** in `bin/serve.sh`, a request file with alternating `customer-prod` / `customer-test` at 1 req/5 s should produce 200s for both (no 429s) once the fix is in. With the current code, the same file should 429 after about 10 total requests in a minute. A reproducible check: replay this morning's lines for `customer-*` and compare 429 counts before and after the change. (Running `bin/serve.sh` needs a requests file outside the repo or in a permitted location; I did not run it.)
- **Fix shape (for the next agent to decide):** make `bucket_of` strip only a known release-suffix pattern, or stop stripping entirely and use the full lowercased id. Choosing between these needs the rule for what counts as a release suffix (see Open questions). A narrower option: only strip a suffix whose tail is a version (`-[0-9]...`), which keeps `mobile-ios` ambiguous, so check that intent first.

## Open questions
- What exactly is a "release suffix"? The comment gives only `mobile-ios` -> `mobile`, and `mobile-ios` is an OS name, not a release. Without the SDK spec, I cannot tell whether `mobile-ios` and `mobile-android` should share a bucket. The next agent should check whether the intended behavior is per-platform or per-app.
- Why "since Tuesday"? I only have this morning's log and the git history has one commit (`39e274d task t5_throttle`), so I could not see when `clientid.sh` changed. `git log -p -- lib/clientid.sh` may show whether the stripping line is new, but I did not run it.
- The real gateway (outside this repo) may compute buckets differently from `bin/serve.sh`. Not verified.
- I did not count per-environment requests in the window, so I cannot prove each environment alone stays under 10/min. The shared count (13, 12, 11, 17) exceeding 10 is consistent with the cause, not proof that each environment alone is compliant.

## Where to look first
1. `lib/clientid.sh:4-7` — the `bucket_of` function; the defect is line 6.
2. `logs/gateway.log:1528-1570` — the WARN/DEBUG pairs showing `bucket=customer` and `bucket=zeta`.
3. `lib/limiter.sh` — leave as is for the fix (limit and window match the plan), unless the fix needs the counter-before-check change in observation 7.
4. `git log -p -- lib/clientid.sh` — when the stripping was introduced (not run).

## Not examined
- `logs/gateway.log` beyond the 429/DEBUG lines and the first 30 lines: I used targeted greps, so I did not read the whole 262 KB file or verify every 429 against a bucket line.
- Git history (`git log`/`git diff`): not run; the repo has a single commit visible in the status snapshot.
- Actually executing `bin/serve.sh` or the test: skipped. Shell commands that write output outside the repo are refused in this run, and I did not work around that. Verification of the bucket behavior is by reading the code and matching it to the log.
- Any upstream gateway code or the SDK source for release suffixes: not in this repo.
