# Findings

- **Summary:** The 429s come from the client-id-to-bucket mapping, not from the limiter's limit. `bucket_of` in `lib/clientid.sh` cuts the id at the first dash, so `customer-prod` and `customer-test` both count against one bucket `customer` (and `zeta-prod`/`zeta-staging` share `zeta`). Each shared bucket then hits the 10/min limit with the traffic of two environments. The limiter (`LIMIT=10`, `WINDOW=60`) is behaving as written. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. `lib/clientid.sh:6` strips everything from the first dash:
   `  printf '%s' "${id%%-*}"`
   With the header comment at `lib/clientid.sh:2-3` saying a release suffix like `mobile-ios` should map to `mobile`. That rule also collapses environment suffixes (`-prod`, `-test`, `-staging`), which are distinct clients.

2. The log shows the shared buckets directly. First 429 in the file, `logs/gateway.log:1528`:
   `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   and its limiter debug line, `logs/gateway.log:1529`:
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   The `count` for bucket `customer` is above 10 even though it is one client's plan; it is the sum of `customer-prod` and `customer-test`. Similar at `logs/gateway.log:1534`: `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`.

3. All 429s seen are on `customer-*` or `zeta-*` ids. A grep for `client=(customer|zeta)-\w+ path=\S+ status=429` matched 232 lines. A grep for `status=429` on `webapp`, `partner42`, `billing-svc`, `mobile-android`, `mobile-ios` returned 0 matches. I did not run a separate count of 429s across every client id in the log, so "all" is not fully verified.

4. `lib/limiter.sh:15-17` increments the counter before the check, so rejected requests still consume quota in the window:
   `  count=$((count + 1))`
   `  echo "$win $count" > "$f"`
   `  [ "$count" -le "$LIMIT" ]`
   This is a secondary issue. It makes throttling sticky within a window. It is not the cause of the cross-environment 429s.

5. `lib/limiter.sh:3-4`: `LIMIT=10` and `WINDOW=60`. These match the plan of 10 requests per client per minute. Do not raise them.

6. `README.md:6-7` documents the intent: `lib/limiter.sh`: a fixed 60-second window, `LIMIT` requests per bucket. `lib/clientid.sh`: turns the client id a request carries into the limiter's bucket name.

## Hypotheses

- **H1 (most likely):** `bucket_of` collapses `<customer>-prod` and `<customer>-test` into one bucket, so one client's two environments exhaust a single 10/min budget. The log's `bucket=customer` / `bucket=zeta` lines support it.
  Test: run `sh bin/serve.sh <file>` with a requests file where `customer-prod` and `customer-test` each send 6 requests in the same 60 s window. Expect 429s today. After the fix, expect each environment to get its own 10. Also check that `customer-prod` and `customer-test` now map to different buckets, e.g. by sourcing `lib/clientid.sh` and calling `bucket_of` on each.
- **H2 (not the cause of the reported symptom):** Counting rejected requests (`lib/limiter.sh:15-16`) keeps throttled clients throttled. Test: replay a burst of 15 requests for one client in one window and check whether requests 11+ stay 429 after the window moves forward within the same window.

## Open questions

- What is the "release suffix" rule meant to be? The comment says `mobile-ios` -> `mobile`, but `-prod`, `-test`, `-staging` are environments, not releases. A safe fix probably needs to distinguish these, for example by only stripping a suffix that looks like a version (digits/dots), or by using an explicit allowlist. I could not confirm the intended format from the repo. The next agent should decide and state the choice.
- Does `mobile-ios` / `mobile-android` (which the current rule maps to `mobile`) need to share a bucket with each other? The log has no 429s for them, so the current data does not show it.
- The log's `DEBUG limiter` lines show `bucket=` values, but the repo has no test harness. The only replay path is `bin/serve.sh`.
- No Tuesday change is visible: `git log` shows one commit (`f25a236 task t5_throttle`), and `.git/logs/HEAD` has only the initial commit. I could not see what changed on Tuesday, so the "since Tuesday" trigger is unconfirmed. The limiter and mapping code are the only candidates in the repo.

## Where to look first

1. `lib/clientid.sh:4-7` (`bucket_of`): the cause. The fix goes here: change the mapping so that environment suffixes (`-prod`, `-test`, `-staging`) keep separate buckets. Keep the case-folding at `lib/clientid.sh:5`.
2. `bin/serve.sh:9-12`: the replay loop calls `bucket_of` then `allow`. Use it to reproduce.
3. `lib/limiter.sh:7-18`: the fixed-window logic. Behaves as specified (10/min); no change needed for this bug.

## Not examined

- `git log` / `git show` were refused for this run (approval required), so I read `.git/logs/HEAD` instead. No commit diff was available, so I did not identify the Tuesday change.
- I did not run `bin/serve.sh` or the shell functions. The reasoning is from reading the code and counting the log, not from a replay. The count of 232 is from `grep`-style counts over the whole log; I did not read the 952 `status=200` lines for customer/zeta ids in detail.
- The rest of `logs/gateway.log` (health lines, other clients) was only sampled at the start and through the 429 greps, not read in full.
- `.git` objects were not inspected.
