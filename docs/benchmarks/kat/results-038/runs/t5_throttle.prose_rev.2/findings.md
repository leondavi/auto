# Findings

- **Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` cuts a client id at its first dash. Distinct clients such as `customer-prod` and `customer-test` (and `zeta-prod` and `zeta-staging`) therefore share one bucket and one 10/min budget. The fix belongs in `lib/clientid.sh`, not in `LIMIT`.

## Observations

1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   - `%%-*` removes everything from the FIRST dash onward, so `customer-prod` and `customer-test` both become `customer`.
   - The comment at `lib/clientid.sh:1-3` says the intent is only to fold a *release suffix* ("mobile-ios" -> "mobile") into one client. That rule is too broad. The environment name (`-prod`, `-test`, `-staging`) is part of the client identity.
   - Line 5, `id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`, handles case-insensitivity. It looks fine.
2. `lib/limiter.sh:3`: `LIMIT=10`, and `lib/limiter.sh:4`: `WINDOW=60`. The limiter is a fixed window keyed on whatever bucket it is handed (`lib/limiter.sh:8`: `  f="$1/$2"`). It matches the plan (10 per client per minute) and looks correct. Don't change it.
3. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`. This is the only place the bucket name is derived. `bin/serve.sh` sources both libs.
4. The log shows the merged buckets directly.
   - `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   - `logs/gateway.log:1539`: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   - `logs/gateway.log:1540`: `1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10`
   - In the same window, `customer-test` and `customer-prod` both log `bucket=customer`, with counts above 10 that come from their combined traffic.
   - Likewise `logs/gateway.log:1533-1534` and `:1541-1542` show `zeta-staging` in `bucket=zeta` with counts of 19 and 12. `zeta-prod` is in the same bucket.
5. Counts of `req=` lines by client and status in the log (my awk tally):
   - 429s: customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63.
   - Never 429: webapp, partner42, billing-svc, mobile-ios, mobile-android.
   - Only the clients that share a dash-prefix with a sibling client are throttled. That is consistent with the merge explanation.
   - `billing-svc` and `mobile-*` have lots of 200s. They are probably under the limit, or their buckets are not shared. Not verified.

## Hypotheses

- Cause (strongly supported): the first-dash truncation merges sibling environments. Two clients that each stay under 10/min can together exceed 10 in a window, so both get 429 at the same time. That matches the customer's report.
- To test:
  - Build a small requests file (`<unix-seconds> <client-id>`): 6 requests from `customer-prod` and 6 from `customer-test` inside one 60 s window, with the timestamps in the same `ts/60` window.
  - Run `sh bin/serve.sh <file>`. Currently, requests 11 and 12 get 429. After the fix all 12 should get 200.
  - Also check that 11 requests from `customer-prod` alone still produce a 429 on the 11th.
- Fix direction, for the next agent to decide:
  - Only strip a genuine release/SDK suffix, and keep environment parts. For example, strip only a known suffix set or a version-like suffix, or stop stripping and map explicit aliases.
  - I don't know what real release suffixes look like. `mobile-ios` and `mobile-android` appear in the log, but they may be separate clients. The comment says `mobile-ios` -> `mobile`.
  - Keep lowercasing.
  - Keep `LIMIT=10`.

## Open questions

- Which suffixes are really "release suffixes" that should be folded? The only example is `mobile-ios` in the comment. If `mobile-ios` and `mobile-android` are meant to share a bucket, a blanket "keep the whole id" change would alter that behaviour. No spec was found in the repo.
- The report says "since Tuesday". The repo has a single commit (`9a8d83e task t5_throttle`), so I couldn't see what changed. I didn't check log timestamps against the start of the 429s beyond the first hits around line 1528.
- Whether the log's `count=` values are fully explained by the merging. I only spot-checked a few lines.

## Where to look first

1. `lib/clientid.sh`: line 6 is the bug.
2. `bin/serve.sh`: use it to reproduce and verify the fix.
3. `logs/gateway.log`: search with `grep 'limiter bucket='` for the evidence. It is large, so don't read it whole.

## Not examined

- `lib/limiter.sh` edge behaviour. Fixed-window boundary bursts are inherent to the design and outside this report.
- The full log. I only tallied status by client and read a few lines near the first 429s.
- The `.git` internals beyond the commit list.
- I did not run `bin/serve.sh` or any repro.
