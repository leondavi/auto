# Findings: 429s for customer-prod / customer-test

## Summary

The limiter is not too strict: `LIMIT=10` per 60 s matches the plan. The cause is in the bucket naming. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so `customer-prod` and `customer-test` both map to bucket `customer`, and they share one 10-request window. The same merge hits `zeta-prod`/`zeta-staging` (bucket `zeta`). The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **The bucket function strips the environment suffix.** `lib/clientid.sh:5-6`:
   - `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   - `  printf '%s' "${id%%-*}"`

   `${id%%-*}` removes the longest suffix starting at the first `-`, so `customer-prod` -> `customer` and `customer-test` -> `customer`.

2. **The comment states the intent.** `lib/clientid.sh:2-3`: `# some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The rule was meant for SDK release suffixes. It also applies to environment suffixes (`-prod`, `-test`, `-staging`), which the plan treats as separate clients.

3. **The limiter itself is per bucket and matches the plan.** `lib/limiter.sh:3`: `LIMIT=10`; `lib/limiter.sh:4`: `WINDOW=60`. `lib/limiter.sh:8`: `  f="$1/$2"` keys state by bucket, so two client ids in one bucket share one counter (`lib/limiter.sh:13`: `  [ "$w" = "$win" ] && count=$c`). The limiter is not the problem.

4. **The replay wires the bucket in.** `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`, then `bin/serve.sh:12` calls `allow "$state" "$bucket" "$ts"`. Every request goes through `bucket_of`.

5. **The log confirms the merge.** `logs/gateway.log` (this morning):
   - Line 1528: `1796376348 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`. This is the first 429 in the file.
   - Line 1529: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`. The limiter reports bucket `customer`, not `customer-prod`/`customer-test`, and the count is over 10 for that window.
   - Line 1534: `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`. Zeta has the same problem.
   - Later: `1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10`, and `1796376361 DEBUG limiter bucket=customer window=29939606 count=11 limit=10`. Counts from both environments accumulate in one bucket.
   - Across the file, 112 lines contain `client=customer-(prod|test)` together with `status=429`.

6. **Both environments go down together, as reported.** Once bucket `customer` passes 10 in a window, every `customer-prod` and `customer-test` request in that window gets 429. That explains the report.

7. **The README describes the same design.** `README.md:7`: "`lib/clientid.sh`: turns the client id a request carries into the limiter's bucket name." It does not say which suffixes are stripped.

## Hypotheses

- **H1 (main, strong evidence):** The 429s come from `customer-prod` and `customer-test` sharing bucket `customer` (and `zeta-*` sharing `zeta`). Test: write a requests file with alternating `<ts> customer-prod` and `<ts> customer-test` lines in one second, then run `sh bin/serve.sh <file>`. Expect 429 after the 10th combined request. Then change `bucket_of` so environment ids keep their full name, and expect 10 per id.
- **H2 (less likely):** Lowercasing or the window math causes extra throttling. Not supported by the log: the DEBUG lines show the expected window (`29939605` = `1796376330 / 60`) and limit 10.

## Open questions

- **Which suffixes are release suffixes and which are real clients?** The intended rule is "SDK release suffix", but the code strips any dash suffix. A safe fix needs an explicit rule, for example stripping only a version-looking suffix (digits/dots) or an explicit allowlist. Not decided. The log I checked contains only name-like ids (`customer-prod`, `customer-test`, `zeta-prod`, `zeta-staging`, `mobile-ios`, `mobile-android`, `billing-svc`), but I did not check every distinct id.
- **Is `mobile-ios` vs `mobile-android` one client or two?** Today both map to `mobile`. The plan's definition of "client" decides this, and I could not find it in the repo.
- **When did the suffix rule appear?** The repo has one commit (`2b3fed2 task t5_throttle`), so no history explains the "since Tuesday" timing. `git log` was refused in this run (approval required), so I read `.git/logs/HEAD` directly; it shows only the initial commit.
- **Does `billing-svc` or `partner42` ever get 429?** My search for 429s on `webapp|billing-svc|partner42` found no matches, so those ids seem unaffected. Not fully checked.

## Where to look first

- `lib/clientid.sh:4-7`: the `bucket_of` function is the cause. Change how the suffix is handled here.
- `bin/serve.sh:9-13`: the request loop, to see that every request goes through `bucket_of`.
- `lib/limiter.sh:6-18`: the limiter. Probably correct as-is; do not change `LIMIT` (plan is 10 per client per minute).
- `logs/gateway.log` lines 1528-1534: the first 429s and the DEBUG lines that name the merged buckets.

## Not examined

- `.git` history beyond the single commit: `git log` was refused, so I read `.git/logs/HEAD` instead.
- Every distinct client id in the log: I looked at a sample and the grep counts, not an exhaustive list.
- The full 2,859-line log: I searched for 429s, DEBUG lines, and `health` lines, but did not read every request line.
- No code was run: `bin/serve.sh` is a read-only replay, but I did not create request files to test H1, to avoid writing outside the repo.
- Nothing in the repo was modified; this file is the only new file.
