# Findings: 429 storm on customer-* and zeta-* clients

## Summary

The limiter's bucket key is wrong, not its limit. `lib/clientid.sh` strips everything after the first dash from the client id, so `customer-prod` and `customer-test` share one bucket (`customer`), and `zeta-prod` and `zeta-staging` share another (`zeta`). Each shared bucket gets only 10 requests per 60 s window across both environments, which is why both of the customer's environments were throttled together. The limit of 10 per client per minute in `lib/limiter.sh` matches the plan and should stay as it is. The fix belongs in `lib/clientid.sh`.

## Observations

1. **The bucket key drops the environment suffix.** `lib/clientid.sh:6`:
   `  printf '%s' "${id%%-*}"`
   This keeps only the text before the first `-`. The same file's comment, lines 2-3, says the stripping is meant for release suffixes, for example `mobile-ios` to `mobile`: `# some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which`

2. **The log shows the shared bucket directly.** The DEBUG lines name the bucket, not the client:
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`
   Both `customer-test` and `customer-prod` requests hit `bucket=customer`. Counts like `count=13` and `count=19` in one window mean the combined traffic of two environments is being counted against 10.

3. **429s start in the morning and only hit the two shared-prefix families.** The first throttled request is `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`. Over the whole log there are 232 `status=429` lines, all for these clients:
   - `customer-prod`: 67
   - `customer-test`: 45
   - `zeta-prod`: 57
   - `zeta-staging`: 63
   No `webapp`, `billing-svc`, `partner42`, or `mobile-*` request is throttled.

4. **Per-minute counts show the cause.** I computed requests per minute (`int(ts/60)`) using the raw client id and the bucket prefix. Using the raw client id, 25 client-minutes exceed 10. Using the bucket prefix, 110 bucket-minutes exceed 10. Per-bucket maxima: `zeta` 21, `customer` 20, `mobile` 19. The ~4x difference shows that the shared buckets, not any one environment, are over the plan's 10/min.

5. **The limiter itself is consistent with its comment.** `lib/limiter.sh:2-3`:
   `# The plan says 10 per client per minute. (Ops asked whether 10 is too strict.)`
   `LIMIT=10`
   The fixed-window logic (`lib/limiter.sh:9-17`) uses `win=$(( $3 / WINDOW ))` with `WINDOW=60`, and the window ids in the DEBUG lines (for example `29939605` for ts `1796376330`) agree with that arithmetic. I found no off-by-one in the window or the count.

6. **The replay driver uses the bucket for each request.** `bin/serve.sh:11-12`:
   `  bucket=$(bucket_of "$client")`
   `  if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`
   So `bin/serve.sh` reproduces the production behaviour: every request goes through `bucket_of`, and the 429 decision is per bucket.

7. **Other clients exceed 10/min with no 429 logged.** The same per-minute count shows `webapp` at 11 requests in one window (window 29939581) and `mobile-android` at 11 and 14 (windows 29939615 and 29939623), with `mobile-ios` at 13 (window 29939595). The log has no 429 for any of these, and no `limiter` DEBUG line for `bucket=mobile` or `bucket=webapp`. Either the log does not record every throttle decision, or the limiter is not applied to these buckets. This needs a check; see Open questions.

## Hypotheses

- **H1 (primary, strong evidence):** `bucket_of` collapses `<client>-<env>` to `<client>`, so `customer-prod` + `customer-test` share the 10/min budget and `zeta-prod` + `zeta-staging` do too. This explains why both customer environments were cut off together, and why `zeta` shows up at the same time. The fix is to stop collapsing environment suffixes in `lib/clientid.sh`. Test: with `bin/serve.sh`, feed a requests file where `customer-prod` sends 10 requests and `customer-test` sends 10 requests in the same minute. The current code should give 200 for 10 and 429 for 10. After the fix, all 20 should return 200 (each environment has its own 10).

- **H2:** The release-suffix rule was meant for SDK versions, not environments. Stripping only the known release-suffix pattern (or no stripping at all, keeping only case folding) would fix the environments without changing the case-insensitive behaviour. Test: check whether any real client id carries an SDK release suffix (for example `mobile-ios`). `mobile-ios` and `mobile-android` are different platforms, and both currently map to `mobile`, which may also be wrong. This is for the fixer to decide.

- **H3:** The "since Tuesday" start date probably came from a change to `lib/clientid.sh` (the `${id%%-*}` line or the case-fold line). The repo has one commit (`91a6018 task t5_throttle`), so git history cannot confirm this. `git log -p -- lib/clientid.sh` would show it if there is history.

## Open questions

1. **Does the plan limit per client id or per customer?** The report says both environments are "cut off", and the limiter comment says "per client". I assumed each environment (`customer-prod`, `customer-test`) is its own client with its own 10/min. If the plan intends one budget per customer, the bucket would be right and the limit would need a different reading. Nothing in the repo settles this; the next agent should treat the per-environment reading as the working assumption and say so.

2. **Why no 429s for `mobile-*` or `webapp`?** Their raw and bucket counts exceed 10 in several minutes (see Observation 7), but the log shows no throttles for them and no DEBUG lines for those buckets. Possibilities: the log only records throttles for some buckets, the gateway logs 429s sampled, or the production gateway uses different code from `lib/`. I could not settle this from the log alone. A check: confirm whether the production gateway runs `lib/clientid.sh` and `lib/limiter.sh` from this repo.

3. **Is the production gateway the code in this repo?** The repo has only `bin/serve.sh` (a replay driver) and the two `lib/` files; there is no server. `logs/gateway.log` is from the live service. I assumed the live service uses the same `bucket_of` and `allow`.

4. **Does the fix change `mobile` behaviour?** Changing `bucket_of` will split `mobile-ios` and `mobile-android` (and any other suffixed ids) into separate buckets. That is more permissive for mobile than today. The task says not to make the limiter looser than the plan, so the fixer should check what the plan says per platform.

## Where to look first

- `lib/clientid.sh:4-7`: the `bucket_of` function. Line 6 (`printf '%s' "${id%%-*}"`) is the cause. Lines 1-3 explain the intent (release suffix, not environment), which the fix should keep.
- `lib/limiter.sh:2-3` and `:7-18`: `LIMIT` and `allow`. The limit (10) and the window logic look correct; do not change them to make the 429s go away.
- `bin/serve.sh:9-12`: the replay loop. Use it to reproduce the bug and verify the fix, with requests for `customer-prod` and `customer-test` in the same minute.
- `logs/gateway.log`: `grep 'limiter bucket=customer'` and `grep 'status=429'`. The DEBUG `bucket=` names are the quickest proof of the shared bucket.

## Not examined

- **Git history:** only the repo's latest commit is visible in the task context; I did not run `git log` on `lib/` to date the change.
- **Full log time series:** I looked at the first lines, the 429 lines, the DEBUG lines and per-minute counts. I did not reconstruct the full per-window state machine by replaying the log.
- **`README.md`:** it describes the limiter and driver; I read it, nothing more.
- **Nothing was run:** I did not execute `bin/serve.sh` on a test file, because it would need a temp requests file outside the allowed commands. The reproduction in H1 is written but not executed, so H1 is supported by the log evidence, not by a replay.
- **No repository files were changed.** The only file created is `findings.md`.
