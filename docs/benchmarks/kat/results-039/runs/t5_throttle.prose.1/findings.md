# Findings: customer-prod / customer-test throttled

## Summary

The 429s are not caused by the limiter's limit (10/min is applied correctly). The client-id-to-bucket mapping in `lib/clientid.sh` strips everything after the first dash, so `customer-prod` and `customer-test` (and every other `<name>-<env>` client, e.g. `zeta-prod`/`zeta-staging`) are counted in one shared bucket (`customer`, `zeta`). Two environments therefore share one 10-requests-per-minute budget, which is why both were cut off together. The fix belongs in `bucket_of` in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **The bucket function strips any dashed suffix** (`lib/clientid.sh:6`):
   `printf '%s' "${id%%-*}"`
   `%%-*` removes the longest suffix starting at the first `-`, so `customer-prod` -> `customer` and `customer-test` -> `customer`.

2. **The comment describes only release suffixes, but the code does not check for one** (`lib/clientid.sh:1-3`):
   `# ... some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which`
   `# must not count as a separate client.`
   The stated intent is narrower than the code: the code strips any suffix. The log contains no version-style suffixes (searched `client=[A-Za-z0-9]+-[0-9vV]...`: 0 matches); the dashed ids seen are environment or platform names (`customer-prod`, `customer-test`, `zeta-prod`, `zeta-staging`, `mobile-ios`, `mobile-android`, `billing-svc`).

3. **The limiter is correct for its input** (`lib/limiter.sh:3-4`, `lib/limiter.sh:6-18`):
   `LIMIT=10` / `WINDOW=60`, a fixed window keyed by `$3 / WINDOW`. The limiter only ever sees the bucket name, so it cannot tell `customer-prod` from `customer-test`.

4. **The log shows the shared bucket directly.** Limiter debug lines use the bucket name, and none use a dashed name (`grep 'bucket=[a-z0-9]+-'` in `logs/gateway.log`: 0 matches). Example, the first throttled request in the log (`logs/gateway.log:1528`):
   `1528:1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   `1529:1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   The count is 13 for a bucket with a limit of 10, and the request came from `customer-test`. Other throttled requests in the same range come from `customer-prod` (`logs/gateway.log:1539`, `1540`: `bucket=customer ... count=12`), so both environments are counted in the same bucket.

5. **The same collapse affects other clients, so this is not only the customer.** `zeta-staging` and `zeta-prod` both map to `zeta`; the log shows `1534: ... bucket=zeta window=29939605 count=19 limit=10` and `1533: ... client=zeta-staging ... status=429`. `mobile-ios` and `mobile-android` map to `mobile` (the comment's own example at `lib/clientid.sh:2` is `"mobile-ios" -> "mobile"`).

6. **Throttled requests are still counted.** `lib/limiter.sh:15-17`:
   `count=$((count + 1))` / `echo "$win $count" > "$f"` / `[ "$count" -le "$LIMIT" ]`
   The counter is incremented and written before the limit check, so rejected requests still consume the window. A client that retries after a 429 keeps its bucket saturated. This is a secondary issue and is probably intended behavior for a fixed-window limiter, but it makes the blast radius of the shared bucket worse. It is not the root cause.

7. **Shape of the log:** 1253 lines contain `customer`/`mobile` (grep count), 232 lines are `status=429`. The first 429 in the file is at line 1528 (`1796376330`). Lines before 1528 contain no 429s. The log's window values (`window=29939605`) equal `1796376330 / 60`, so the debug window is the same unix-minute bucket as the request time.

## Hypotheses

- **H1 (primary, strong evidence):** The shared bucket is caused by `bucket_of` in `lib/clientid.sh:4-7`. Splitting `customer-prod` and `customer-test` into separate buckets should stop the cross-environment 429s. Test: replay `bin/serve.sh` with a requests file containing `customer-prod` and `customer-test` at the same second, 10 each. Before the fix, the 11th-20th requests get 429; after the fix, all 20 get 200.
- **H2 (secondary):** Changing the mapping does not change the per-client limit. Each full client id should still get 10 per minute. Test: send 11 requests for one id; the 11th should be 429.
- **H3 (open):** The bucket should probably be the full client id, not the id minus its suffix. If so, `mobile-ios` and `mobile-android` would also become separate buckets, which changes the behavior the comment describes (`mobile-ios` -> `mobile`).

## Open questions

- **Q1:** Which suffixes must be collapsed? The comment says release suffixes (`mobile-ios` -> `mobile`), but the code collapses all suffixes. The log has no release-style suffixes, so a fix that strips only version-like suffixes (e.g. `-v<digits>` or `-<digits>.<digits>`) is a plausible choice. Nothing in the repo defines the SDK suffix format; this needs confirmation from the SDK owners or the plan documentation.
- **Q2:** Is the `mobile` collapse (`mobile-ios` + `mobile-android`) intended? The comment's own example says it is. If it is, the fix must keep that case while separating `customer-prod`/`customer-test`, which a blanket change to `bucket_of` would break.
- **Q3:** "Since Tuesday": the repo has one commit (`305ba3d task t5_throttle`), so git history cannot show when `bucket_of` changed. The log's first 429 is at unix `1796376330`; the log starts at `1796374801`. I could not establish the change date from the repo.
- **Q4:** Should rejected requests count toward the window (see observation 6)? Changing that alters plan semantics and was not part of the report, so I did not treat it as a fix.

## Where to look first

1. `lib/clientid.sh:4-7` (`bucket_of`). This is the root cause. The fix belongs here.
2. `bin/serve.sh:11` (`bucket=$(bucket_of "$client")`). This is the only caller in the repo. It passes the raw client id, so the mapping is the only point where the names collapse.
3. `lib/limiter.sh:3-4` (LIMIT/WINDOW). Confirm the plan value is 10 per client per minute. It is, and it should stay unchanged.
4. `README.md:6-7`. Describes the bucket mapping in one line; update it with the fix.
5. `logs/gateway.log:1528-1540`. The evidence for the shared bucket, with the first throttled requests.

## Not examined

- I did not open `logs/gateway.log` beyond the first 30 lines and targeted searches (`status=429`, `bucket=`, `client=`). Each 429 line was not reviewed for its own bucket count; the sampled lines show the pattern consistently.
- I did not check whether any client id other than `customer`, `zeta`, and `mobile` is affected. A full list of distinct client ids was not produced.
- I did not run `bin/serve.sh` to reproduce. Shell commands other than file reads and searches were refused in this run (e.g. `git log`), so the behavior was reasoned from the code and the log, not replayed. The reproduction in H1 is the next step.
- `.git` contents were checked only through `.git/logs/HEAD`, which shows one commit.
