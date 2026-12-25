# Findings: customer-prod and customer-test throttled together

## Summary

The 429s are not a too-strict limiter. `lib/clientid.sh` maps every client id to the text before its first dash, so `customer-prod` and `customer-test` (and `zeta-prod` / `zeta-staging`) share one limiter bucket. Their requests add up against one 10/minute budget. The limiter (`LIMIT=10`) is correct per plan; the bucket key is wrong. Fix belongs in `lib/clientid.sh`, not `lib/limiter.sh`.

## Observations

1. **Bucket key strips everything after the first dash** (most important)
   - `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   - `%%-*` removes the longest suffix matching `-*`, i.e. from the first dash onward. `customer-prod` -> `customer`, `customer-test` -> `customer`.
   - The comment at `lib/clientid.sh:2` says this is for release suffixes: `# some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which`. Environment suffixes are treated the same way, which is the bug.

2. **The log shows the two environments sharing one bucket**
   - `logs/gateway.log:1529`: `DEBUG limiter bucket=customer window=29939605 count=13 limit=10` (preceded by `WARN ... req=001511 client=customer-test ... status=429` at line 1528).
   - `logs/gateway.log:1540`: `DEBUG limiter bucket=customer window=29939605 count=12 limit=10` (line 1539 is `client=customer-prod ... status=429`).
   - `logs/gateway.log:1548`: `DEBUG limiter bucket=customer window=29939605 count=11 limit=10`, for `client=customer-test` at line 1547.
   - Same pattern for zeta: `logs/gateway.log:1534`: `DEBUG limiter bucket=zeta window=29939605 count=19 limit=10` (for `client=zeta-staging`); `logs/gateway.log:1564`: `zeta-prod` 429 in the same window.
   - Count of log lines with `client=customer-(prod|test)` and `status=429`: 112.
   - The window value is the same across these lines (`29939605` = unix seconds / 60), consistent with one shared counter.

3. **Limiter logic is a plain fixed window; no obvious bug in it**
   - `lib/limiter.sh:3`: `LIMIT=10`, matches the plan.
   - `lib/limiter.sh:9`: `win=$(( $3 / WINDOW ))`, window index is correct.
   - `lib/limiter.sh:13`: `[ "$w" = "$win" ] && count=$c`, resets count on a new window.
   - `lib/limiter.sh:16`: `echo "$win $count" > "$f"` runs before the check, so rejected requests still increment the count (log shows counts up to 19 against limit 10). This is probably intended for a fixed window and does not cause the over-throttling by itself, but it means a throttled client keeps incrementing; worth a decision by the fixer, not necessarily a change.

4. **Docs describe the intended behaviour**
   - `README.md:6-7`: `lib/limiter.sh`: a fixed 60-second window, `LIMIT` requests per bucket.` / `lib/clientid.sh`: turns the client id a request carries into the limiter's bucket name.`
   - The README does not say that environments should share a bucket.

5. **Replay harness**
   - `bin/serve.sh:11-12`: `bucket=$(bucket_of "$client")` then `if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`. This is the only caller seen; the fix should be verifiable by replaying `logs/gateway.log`-derived requests through `sh bin/serve.sh <file>` (input format `<unix-seconds> <client-id>`).

## Hypotheses

- **H1 (main):** `bucket_of` truncates at the first dash, so `customer-prod` and `customer-test` share bucket `customer`, and `zeta-*` share `zeta`. Each shared bucket hits 10/min on the combined traffic.
  - Test: replay the log's request sequence (`awk`/`sed` the `ts client` fields from `logs/gateway.log`) through `sh bin/serve.sh`, then compare against the logged status. Expect 429s on customer-* and zeta-* earlier than in a per-full-id run. Or simpler: check that `bucket_of customer-prod` prints `customer`.
- **H2 (fix direction):** keep case-folding (line 5) but only strip a suffix that is a known SDK release suffix, or do not strip at all and give each full id its own bucket. Choosing between these needs the list of real SDK suffixes (not in repo). Per-full-id is the safe default if the suffix list is unknown, but it would change behaviour for `mobile-ios` / `mobile-android` (currently one `mobile` bucket) — that is a looser limit for those clients, so the plan limit should be checked for them.

## Open questions

- Which client id suffixes are actually SDK release suffixes (should stay merged) vs environment/app names (must stay separate)? Not documented in repo.
- Was the truncation introduced in the "Tuesday" change? The repo has only one commit (`daa5ebd task t5_throttle`), so git history cannot show it. Not verified.
- Are `mobile-ios` and `mobile-android` meant to share one plan budget? Log shows both as separate ids (`logs/gateway.log` lines 7 and 22).
- Whether the 10/min plan applies per full client id or per customer account. The task says "per client", which I read as per full client id.

## Where to look first

1. `lib/clientid.sh:4-7` — `bucket_of`; the truncation on line 6 is the cause.
2. `logs/gateway.log:1528-1529` and `:1539-1540` — example of customer-test and customer-prod hitting the shared `customer` bucket.
3. `lib/limiter.sh:3,13,16` — limit and counting; no change needed for the core bug.
4. `bin/serve.sh:9-13` — replay loop; use it to verify a fix.

## Not examined

- Full `logs/gateway.log` beyond samples and grep counts (262 KB). I did not check whether any 429s for customer-* occur at times when only one environment was sending. The DEBUG lines suggest the shared counter explains them, but this was not exhaustively checked.
- `.git` history beyond the single commit; no diff of the "Tuesday" change is available.
- Any gateway code outside this repo that calls `bucket_of`; only `bin/serve.sh` is in the repo.
- Whether the limiter state (`mktemp -d`) persists between runs in production; `bin/serve.sh` uses a fresh temp dir per run.
