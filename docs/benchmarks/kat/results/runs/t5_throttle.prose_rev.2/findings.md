# Findings

- **Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients (`customer-prod`/`customer-test`, `zeta-prod`/`zeta-staging`) share one bucket (`customer`, `zeta`) and share the 10/min budget. The fix belongs in `lib/clientid.sh`, not in `LIMIT`.

## Observations

1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`
   `%%-*` removes the longest suffix starting at the first `-`. Every id collapses to its text before the first dash.
   The comment at `lib/clientid.sh:2-3` says the intent: `some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client.`
   That rule is applied to every client, including ones where the part after the dash is an environment name and not an SDK suffix.
2. `lib/limiter.sh:3` — `LIMIT=10`, and `lib/limiter.sh:4` — `WINDOW=60`. These match the plan (10 per client per minute). The limiter logic at `lib/limiter.sh:7-18` is a plain fixed window per bucket and looks correct. Do not change `LIMIT` or `WINDOW`.
3. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")`. This is the only caller; the bucket name is the limiter's only key (`lib/limiter.sh:8`, `f="$1/$2"`).
4. `logs/gateway.log` has 9 distinct client ids: billing-svc, customer-prod, customer-test, mobile-android, mobile-ios, partner42, webapp, zeta-prod, zeta-staging.
   - Only 4 of them are ever 429'd (232 429s in total): customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63.
   - These are exactly the two pairs that merge into the shared buckets `customer` and `zeta`.
   - The DEBUG limiter lines only ever name `bucket=customer` (112 lines) and `bucket=zeta` (120 lines). Example: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`.
   - The first 429 is at `logs/gateway.log:1528` — `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`.
   - The `count=` values go as high as 19. That is two clients' traffic added together, which is why customer-prod and customer-test are cut off at the same moment.
5. billing-svc, webapp and partner42 have no dash, so they are unaffected. mobile-android and mobile-ios also collapse to `mobile`, but they never get a 429 in this log. They are probably also wrongly merged, but their combined rate is under the limit. No `bucket=mobile` DEBUG lines exist.
6. The log shows nothing wrong with the limiter's counting or window handling. Only the key is wrong.

## Hypotheses

- The cause is the key collision from observation 1. It is nearly proven by the log evidence.
- Test: write a requests file (`<ts> <client>` per line) with 6 requests from `customer-prod` and 6 from `customer-test` in the same minute, and run `sh bin/serve.sh file`. Currently the last 2 return 429. After the fix all 12 should be 200. Also check that 11 requests from one client in a minute still give a 429 on the 11th.
- A tempting wrong fix is raising `LIMIT`. That loosens the plan and is explicitly ruled out.

## Open questions

- The correct rule for what counts as a "release suffix" is not specified. `-ios` and `-android` look like SDK/platform suffixes, while `-prod`, `-test`, `-staging` are environments (separate clients). Options:
  - (a) an allowlist of suffixes to strip (`ios`, `android`, maybe others);
  - (b) don't strip anything except known SDK suffixes;
  - (c) stop stripping and treat the full lowercased id as the bucket.
  Option (c) would make `mobile-ios` and `mobile-android` separate buckets, which may contradict the comment's intent. This needs a decision, or at least a note in the fix.
- `README.md:7` only says the file "turns the client id a request carries into the limiter's bucket name". It gives no list of suffixes.
- I did not find out why this started "Since Tuesday". There is a single git commit, so there is no history to show when the stripping was added.

## Where to look first

- `lib/clientid.sh` — the bug and the place for the fix.
- `lib/limiter.sh` — only to confirm it should stay unchanged.
- `bin/serve.sh` — to reproduce by replay.

## Not examined

- Real latency or health lines in the log. They are irrelevant to the throttling.
- Whether other callers or a real gateway outside this repo use `bucket_of`. The repo has only these 3 scripts plus the log.
- I did not run `bin/serve.sh`. The findings come from reading the code and the log.
