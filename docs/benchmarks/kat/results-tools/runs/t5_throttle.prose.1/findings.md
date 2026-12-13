# Findings: t5_throttle

## Summary

The 429s do not come from the limiter's limit or window. `bucket_of` in `lib/clientid.sh` cuts the client id at the first dash, so `customer-prod` and `customer-test` both map to bucket `customer`, and `zeta-prod` and `zeta-staging` both map to `zeta`. Each shared bucket is allowed 10 requests per minute in total, which is why both customer environments were cut off together. The fix belongs in `lib/clientid.sh`. `lib/limiter.sh` should stay as it is. No repository files were changed. The replay itself was not run (see Not examined), so the cause rests on code reading plus log evidence.

## Observations

1. **The bucket function strips everything after the first dash.** `lib/clientid.sh:6`:
   `  printf '%s' "${id%%-*}"`
   The comment at `lib/clientid.sh:2-3` says the intent was to fold SDK release suffixes such as `mobile-ios` into `mobile`. The code applies the same rule to every dash, including environment suffixes such as `-prod`, `-test` and `-staging`. Tracing it by hand: `customer-prod` lowercases to itself, then `${id%%-*}` gives `customer`.

2. **The limit and window match the plan.** `lib/limiter.sh:3`: `LIMIT=10` and `lib/limiter.sh:4`: `WINDOW=60`. The comment at `lib/limiter.sh:2` says: `# The plan says 10 per client per minute. (Ops asked whether 10 is too strict.)`. The limiter is not too strict for its inputs. It is being given the wrong bucket key.

3. **The log shows only the two families are throttled.** `logs/gateway.log` has 232 lines with `status=429` (Grep count). 112 match `customer-(prod|test)` and 120 match `zeta-(prod|staging)`. A search for 429 lines from `webapp`, `billing-svc` or `mobile` returned no matches.

4. **The DEBUG lines show the shared bucket.** `logs/gateway.log:1528`:
   `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   `logs/gateway.log:1529`:
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   The bucket is `customer`, not `customer-test`. Counts for `customer` pass 10 within one window across both environments: `:1540` count=12, `:1548` count=11, `:1551` count=12, `:1563` count=17.

5. **The `zeta` family shows the same pattern.** `logs/gateway.log:1533`: `client=zeta-staging ... status=429`. `logs/gateway.log:1534`: `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`. `:1567` count=16, `:1580` count=19 (window 29939606).

6. **Denied requests still increment the counter.** `lib/limiter.sh:15-17`:
   `  count=$((count + 1))`
   `  echo "$win $count" > "$f"`
   `  [ "$count" -le "$LIMIT" ]`
   The count is written before the check, so denied requests keep counting. Counts of 17 and 19 appear in the log. This does not cause the wrong throttling, but it makes the overage worse on a shared bucket. It is secondary to observation 1.

7. **The bucket is also used for the case-folding step.** `lib/clientid.sh:5`: `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`. Lowercasing is fine and should be kept.

8. **Replay harness.** `bin/serve.sh:9-13`:
   `while read -r ts client; do` / `[ -n "$ts" ] || continue` / `bucket=$(bucket_of "$client")` / `if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi` / `done < "${1:?requests file}"`
   It reads `<unix-seconds> <client-id>` lines and calls `bucket_of`, so a fix in `clientid.sh` takes effect here. The state directory is a fresh `mktemp -d`, so each run starts with empty counters.

9. **No tests and one commit.** `git log` shows a single commit (`4d7c20c task t5_throttle`). The "since Tuesday" change is not visible in git. There are no test files.

## Hypotheses

- **H1 (main cause, strongly supported by code and log):** `bucket_of` (`lib/clientid.sh:4-7`) merges `customer-prod`/`customer-test` into `customer` and `zeta-prod`/`zeta-staging` into `zeta`. Each merged bucket gets 10 requests per minute combined.
  - Test: write a request file with 6 `customer-prod` lines and 6 `customer-test` lines, all with the same `ts` (for example `1000`), interleaved. Run `sh bin/serve.sh <file>`. Before the fix, all 12 lines fall in bucket `customer`: the first 10 print 200 and the last 2 print 429. After the fix, each id has its own bucket with 6 requests, so all 12 should print 200. Then add 5 more `customer-prod` lines at the same `ts`. That makes 11 `customer-prod` requests in the window, so the first 4 of the added lines print 200 (requests 7 to 10) and the 5th prints 429 (request 11).
- **H2 (fix shape):** strip only known release suffixes (an explicit allow-list such as `-ios`, `-android`, `-web`), or stop stripping. The comment's `mobile-ios` → `mobile` folding then still works, and `customer-prod`/`customer-test` stay separate.
  - Test: after the change, `mobile-ios` and `mobile-android` should map to the intended bucket, and `customer-prod` and `customer-test` should map to different buckets.
- **H3 (not checked):** whether the start of the problem matches a Tuesday deploy. The log has no date and git has no earlier commit, so this cannot be checked from these files.

## Open questions

- **What is a "client" for the plan?** The report says "10 requests per client per minute". If `customer-prod` and `customer-test` are two separate API clients, each gets 10 per minute and the fix is `bucket_of` alone. If they are two environments of one customer account, the plan might cap the customer at 10 per minute in total, and the fix would then be wrong. The repo does not say which. Check the plan definition, or ask the owner, before choosing the rule.
- **Which suffixes are release suffixes?** The repo does not list SDK client ids or release suffixes. An allow-list needs that list from the owner, or a rule that the next agent can justify from the log.
- **Should denied requests count?** Observation 6 is outside the reported bug. The next agent should decide whether to leave it.

## Where to look first

1. `lib/clientid.sh:4-7`: `bucket_of`. This is where the fix belongs.
2. `logs/gateway.log:1528-1571`: a representative burst of `customer` and `zeta` 429s with DEBUG bucket lines.
3. `lib/limiter.sh:3-4`: `LIMIT=10` and `WINDOW=60`. These are correct and should not change.
4. `bin/serve.sh:9-13`: the replay loop. Use it to reproduce the bug with a small request file.

## Not examined

- **Replay not run.** `sh bin/serve.sh <requests-file>` needs a request file as an argument. Creating one is outside the allowed write set (only `findings.md` may be created), and piping input is refused by the shell rule. So the H1 test above has not been run. The reproduction is left for the next agent, who can create the file if allowed.
- **The full log (about 261 KB) was not read line by line.** I used targeted Grep searches for `status=429`, `DEBUG limiter`, `client=`, and the client id families. The counts above come from those searches.
- **`.git` internals and sample hooks** were not examined. They contain no project logic.
