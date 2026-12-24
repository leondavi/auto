# Findings: 429s far above plan

## Summary
The limiter is not too strict. The client-id-to-bucket mapping in `lib/clientid.sh` collapses every id with a dash to its prefix, so `customer-prod` and `customer-test` (and `zeta-prod`, `zeta-staging`, ...) all share one bucket and one 10/min budget. The fix belongs in `lib/clientid.sh` (`bucket_of`), not in `lib/limiter.sh`. The log confirms this: the DEBUG lines show `bucket=customer` and `bucket=zeta` with counts far above `limit=10` in the same window. I did not run the code; the evidence is from reading it and the log.

## Observations

1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   This strips everything from the first dash onward, so `customer-prod` -> `customer`, `customer-test` -> `customer`. The comment on lines 1-3 says a release suffix (e.g. `mobile-ios` -> `mobile`) must not count separately. That is a per-SDK-version concern, but the same expansion also merges distinct environments (`-prod`, `-test`, `-staging`) into one client.

2. `lib/clientid.sh:5`: `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   Lowercasing is applied before the strip. Not a problem by itself.

3. `lib/limiter.sh:3`: `LIMIT=10` and `lib/limiter.sh:4`: `WINDOW=60`. These match the plan (10 per client per minute). `lib/limiter.sh:17`: `  [ "$count" -le "$LIMIT" ]` is the only gate.

4. `logs/gateway.log:1529` (log line 1529): `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   Same window as the 429 at line 1528 for `client=customer-test`. `count=13` for one bucket shows two environments drawing from one counter.

5. `logs/gateway.log:1534`: `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`
   The zeta family (`zeta-prod`, `zeta-staging`) is also merged and is throttled too. This is the same bug, not a separate one.

6. `logs/gateway.log:1540`: `1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10`, with `1539`/`1528`/`1520` showing `status=429` for both `client=customer-prod` and `client=customer-test`.

7. Counts in the log (grep, approximate): 112 lines with `client=customer-* ... status=429`; 232 lines with a dashed client id `client=<name>-<suffix> ... status=429` across all dashed clients. A grep for 429s from dash-less client ids (`client=[a-z]+ ... status=429`) returned zero matches, so no un-dashed client was throttled in this log. I did not count the `billing`/`mobile` families separately.

8. `lib/limiter.sh:16`: `  echo "$win $count" > "$f"` writes the counter even when the request is rejected (line 17 runs after the write). So rejected requests keep incrementing the bucket. This is standard fixed-window behavior and is not the cause of the reported problem, but it means a throttled client stays throttled until the window rolls over.

9. `bin/serve.sh:9-12`: each input line goes through `bucket_of` then `allow`. The replay harness uses the same two libs, so the bug reproduces in the harness.

10. Git history: a single commit (`23c7457 task t5_throttle`). I cannot see what changed "since Tuesday" from git. Nothing in the repo suggests the limiter constants changed.

## Hypotheses
- **Main (strong):** the `${id%%-*}` strip in `bucket_of` merges `customer-prod`/`customer-test` and `zeta-*` into one bucket each. Any client id containing a dash is affected, so the whole fleet of suffixed ids is throttled at 10 per family per minute.
- **Test:** replace `bucket_of` with a version that lowercases and keeps the full id, or strips only a release suffix you can define (e.g., a version segment). Then feed a replay file with 11 requests from `customer-prod` alternating with `customer-test` across one window, and confirm every status is 200 up to 10 per client. Run it with `sh bin/serve.sh <requests-file>`, with the requests file placed outside the repo.
- **Open point to check in the fix:** how do SDK release suffixes look (e.g., `mobile-ios`, `mobile-android`, `billing-svc`)? The fix must still collapse real SDK suffixes if that is intended, otherwise the comment on `lib/clientid.sh:1-3` is violated. The log has `client=mobile-android` (line 9 of the log) and `client=billing-svc`; decide which of those should share a bucket.

## Open questions
- Which suffixes are release/SDK suffixes (should collapse) and which are environments (should not)? The log alone does not say. The two sample names are `mobile-ios`/`mobile-android` and `billing-svc`.
- Why "since Tuesday"? No history in the repo explains it. Possibly the strip was added or changed then (not verifiable here: one commit).
- Did I check the exact count per client against the plan? No. I only saw that counts well above 10 occur in one window for merged buckets.

## Where to look first
- `lib/clientid.sh:4-7` (`bucket_of`): the cause. Change the mapping so distinct environments do not collide.
- `lib/limiter.sh:7-18` (`allow`): correct as written for a per-bucket 10/min fixed window. Do not change `LIMIT`/`WINDOW`; that would make the limiter looser than the plan.
- `logs/gateway.log:1528-1541`: concrete evidence of two environments hitting one `bucket=customer` counter.
- `README.md:7`: states that `clientid.sh` maps the id to the bucket name; the intended mapping is not documented.

## Not examined
- The full 262 KB log beyond targeted greps (counts and DEBUG lines). I did not reconcile each 429 against a per-client replay.
- Not run: `sh bin/serve.sh` on a generated request file (writing a requests file outside the repo was not permitted in this headless run, so the reproduction is by reading only).
- No git diff history beyond the single commit.
