# Findings: t5_throttle

## Summary

The 429s are not the limiter being too strict. `lib/clientid.sh` maps every client id to the text before its first dash, so distinct API clients share one rate-limit bucket. `customer-prod` and `customer-test` both become bucket `customer`, so their requests are counted together against one 10/min limit. Same for `zeta-prod`/`zeta-staging` (bucket `zeta`) and `mobile-ios`/`mobile-android` (bucket `mobile`). The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **The bucket function strips everything after the first dash.** `lib/clientid.sh:4-6`:
   - `bucket_of() {`
   - `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   - `  printf '%s' "${id%%-*}"`

   `${id%%-*}` removes the longest suffix matching `-*`, so `customer-prod` and `customer-test` both yield `customer`. The header comment (`lib/clientid.sh:2-3`) says this is meant for release suffixes such as `mobile-ios` -> `mobile`, but the code cannot tell a release suffix from an environment suffix.

2. **The limiter itself is a plain fixed window, LIMIT=10, WINDOW=60.** `lib/limiter.sh:3`: `LIMIT=10`. `lib/limiter.sh:4`: `WINDOW=60`. The count is per bucket file, not per client id. The limiter does what it is told; the bug is the key it is given.

3. **The replay driver passes the bucket, not the client id, to the limiter.** `bin/serve.sh:11-12`:
   - `  bucket=$(bucket_of "$client")`
   - `  if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`

   Input format per `README.md:3`: `<unix-seconds> <client-id>` per line.

4. **The gateway log shows the shared bucket directly.** The limiter's own DEBUG lines carry `bucket=customer` for both customer clients:
   - `logs/gateway.log:1528`: `WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1529`: `DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   - `logs/gateway.log:1539`: `WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   - `logs/gateway.log:1540`: `DEBUG limiter bucket=customer window=29939605 count=12 limit=10`
   - `logs/gateway.log:1547`: `WARN  gateway req=001526 client=customer-test path=/v2/items status=429 latency_ms=51`
   - `logs/gateway.log:1548`: `DEBUG limiter bucket=customer window=29939605 count=11 limit=10`

   The count on the shared bucket exceeds 10 while the requests are split across two client ids. I did not count the per-id totals per minute; the claim that each id alone stays under 10 is not verified and should be checked by counting `client=customer-prod` and `client=customer-test` lines per window (window = unix-seconds / 60; the DEBUG `window=` value is the same key).

   The same pattern for zeta:
   - `logs/gateway.log:1533`: `WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`
   - `logs/gateway.log:1534`: `DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`
   - `logs/gateway.log:1564`: `WARN  gateway req=001540 client=zeta-prod path=/v2/items status=429 latency_ms=118`
   - `logs/gateway.log:1565`: `DEBUG limiter bucket=zeta window=29939605 count=13 limit=10`

5. **First throttled request.** `logs/gateway.log:1528` (req 001511, customer-test) is the first `status=429` in the file. Lines 1500-1527 show customer-prod and customer-test requests interleaved and returning 200; the first DEBUG line (1529) already reports `count=13` on the shared bucket, which means the shared count was above 10 before the first 429 was logged (the log does not show the earlier count values). Lines 1-40 show the same two clients interleaved from the start of the file. What changed on Tuesday is not visible in the repo.

6. **Log totals:** `status=429` appears 232 times in `logs/gateway.log` (grep count). Client ids seen in the lines I read: `zeta-staging`, `zeta-prod`, `webapp`, `customer-prod`, `customer-test`, `billing-svc`, `mobile-android`, `mobile-ios`, `partner42`. A grep for `client=[^ ]*-[0-9vV]` (version-like suffix) found nothing.

7. **Side effect of the limiter (not the main cause):** `lib/limiter.sh:15-16` increments and writes the count before the check, so rejected requests still consume quota:
   - `  count=$((count + 1))`
   - `  echo "$win $count" > "$f"`

   This is consistent with the DEBUG counts above exceeding LIMIT (11, 12, 13, 17, 18, 19). It means a client that keeps retrying inside a window extends its own lockout only within that window; it is not a reason to loosen the limit.

8. **Git history:** `.git/logs/HEAD` has a single commit, `ace5527 task t5_throttle`. There is no history showing when `clientid.sh` was added, so the Tuesday change cannot be dated from git. `git log -p -- lib` was refused in this run (approval required), so I could not check the history further.

## Hypotheses

- **H1 (primary, strongly supported):** `bucket_of` in `lib/clientid.sh` collapses distinct client ids sharing a prefix before the first dash into one bucket. The `customer` and `zeta` buckets in the log match this exactly.
  - Test: feed `serve.sh` a requests file with `customer-prod` and `customer-test` alternating, under 10 requests total per minute per id. Expect 429s today. After a fix that keys on the full id, expect 200s with the same input.
  - Test: `sh bin/serve.sh <file>` with a file of lines `1700000000 customer-prod` ×5 and `1700000000 customer-test` ×5 should currently give 429 for some of the later lines; with the fix it should give 200 for all ten.
  - Note: I could not run this myself. Creating a requests file needs a write outside the repo, and the only file I may create is `findings.md`. `sh bin/serve.sh` itself is allowed, so the next agent can run it with a file it creates in a scratch location outside `/tmp` if needed, or in the repo before deleting it.

- **H2 (secondary, not proven):** The real gateway (not in this repo) may use the same `bucket_of` or a copy of it. Only `bin/serve.sh` in this repo calls `bucket_of`. The gateway log's `bucket=` field suggests the production path shares the same bucket names, but no gateway source is in the repo to confirm this.

## Open questions

1. **Release-suffix intent vs. environment suffix.** The comment at `lib/clientid.sh:2-3` says a suffix after a dash is a release suffix (`mobile-ios` -> `mobile`). It is unclear whether `mobile-ios` and `mobile-android` should share one bucket. The log does not contain any version-style suffix (grep for `-<digit>` or `-v<digit>` returned no matches). The dashed ids in the log (`customer-prod`, `customer-test`, `zeta-prod`, `zeta-staging`, `mobile-ios`, `mobile-android`, `billing-svc`) are environment- or platform-style. The fix should key on the full id unless a real release-suffix convention exists; this needs confirmation from whoever owns the SDK ids.
2. **Is `customer-prod` + `customer-test` one client or two?** The report says both environments were cut off and the plan is "10 per client per minute". If they are one client under one plan, the shared bucket is intended and the fix is different (the plan limit then applies to the combined traffic, which is what the limiter currently does). The report suggests they are separate, but no plan or account data is in the repo.
3. **Why Tuesday?** Nothing in the repo shows a change on Tuesday. The bucket function may have been changed then, or the SDK may have started sending dashed ids (for example, a new `-test` or `-prod` suffix). The log could be checked for the first date a dashed id appears, but the log only covers this morning.
4. **Is `bucket_of` also used in production?** Only `bin/serve.sh` uses it in this repo.

## Where to look first

1. `lib/clientid.sh:4-6`: the bucket function that collapses ids. This is the fix location. The fix should keep the case-insensitive comparison (`tr 'A-Z' 'a-z'`) and should not change `LIMIT` or `WINDOW`.
2. `logs/gateway.log:1528-1548`: the first throttled requests and the shared-bucket DEBUG lines. This is the evidence.
3. `bin/serve.sh:11-12`: the only caller of `bucket_of` in the repo, and the replay driver for testing.
4. `lib/limiter.sh:3-4` and `:15-17`: the limit and the count-before-check behavior. Only change this if the fix requires it; the limit must stay at 10.
5. `README.md:6-7`: the docs describe `clientid.sh` as turning the id "into the limiter's bucket name", with no mention of the dash rule. The docs should be updated with the fix.

## Not examined

- `git log -p -- lib` was refused (approval required), so the history of `lib/clientid.sh` was not checked. The Tuesday date is therefore not confirmed from history.
- The full log was not read line by line. I read lines 1-40 and 1500-1531 and used grep for `429`, `WARN`, `DEBUG limiter`, and `client=` patterns. The total number of 429s (232) and the buckets seen (`customer`, `zeta`) come from those searches; the count of distinct throttled ids beyond `customer` and `zeta` was not enumerated in full, so there may be other shared buckets (for example `mobile`).
- `bin/serve.sh` was not run; the test in Hypothesis H1 is described, not executed.
- No other source files exist in the repo (the file list was complete: `bin/serve.sh`, `lib/limiter.sh`, `lib/clientid.sh`, `README.md`, `logs/gateway.log`).
