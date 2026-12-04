# Findings

- **Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients that share a prefix (`customer-prod`/`customer-test`, `zeta-prod`/`zeta-staging`) share one 10/min bucket. The fix belongs in `lib/clientid.sh`; leave `LIMIT=10` alone.

## Observations

1. `lib/clientid.sh:4-5` (the function body, lines 4-5 of that file):
   `id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   `printf '%s' "${id%%-*}"`
   `%%-*` removes the longest suffix starting at the first `-`. `customer-prod` and `customer-test` both become `customer`. The comment above it (lines 1-3) says the intent was to fold SDK release suffixes such as `mobile-ios` into `mobile`. That intent is wrong for environment names: `-prod`, `-test`, `-staging` are separate clients.
2. `lib/limiter.sh:2-3`: `LIMIT=10` and `WINDOW=60`. The comment on line 2 reads "The plan says 10 per client per minute." This is correct, and the limiter logic (`allow`, lines 8-15) is a plain fixed window keyed by bucket. `bin/serve.sh:9` calls `bucket=$(bucket_of "$client")`, so the bucket name is the only coupling.
3. `logs/gateway.log` (2859 lines, with `client=` on the request lines). Counts of logged statuses per client:
   - `customer-prod`: 250 x 200, 135 x 429
   - `customer-test`: 220 x 200, 91 x 429
   - `zeta-prod`: 248 x 200, 115 x 429
   - `zeta-staging`: 244 x 200, 127 x 429
   - `webapp`, `billing-svc`, `partner42`, `mobile-ios`, `mobile-android`: 0 x 429
   Only the two clients that have two dash-separated variants, `customer` and `zeta`, are throttled. `zeta` is affected too and was not reported.
4. Per minute (`ts/60`), grouping by the prefix gives n=8-21 requests for `customer` in every minute, e.g. 17 requests with 5 x 429 in one window, 16 with 10 x 429 in another. That is consistent with one shared bucket of 10. Each client alone is probably under 10/min. I did not verify this per client, only the prefix grouping.
5. `README.md:7` says `lib/clientid.sh` "turns the client id a request carries into the limiter's bucket name". The same README describes the suffix folding as a feature.

## Hypotheses

- Proven by reading the code and the log pattern: prefix collapse is the cause. To test it, replay per-minute counts keyed by the full lowercase id; I expect no window to exceed 10 for `customer-*` and `zeta-*`. I could not run `bin/serve.sh` with a temp requests file because redirects were refused. Build the requests with `awk` writing to a file, then run `sh bin/serve.sh <file>`.
- "Since Tuesday" suggests the dash-stripping was introduced then. Git has a single commit (`e3c6277`), so I could not confirm this.
- Fix direction: key the bucket on the full lowercased id, and fold only suffixes that really are SDK release suffixes. `mobile-ios` and `mobile-android` currently share the bucket `mobile`; whether that should stay is a product decision. The log shows no 429s for them, so their combined rate is under 10/min. Do not raise `LIMIT`.
- A safe minimal fix is to drop the `%%-*` stripping and keep the case folding. A narrower one is an explicit allow-list of SDK suffixes, if the folding is genuinely needed.

## Open questions

- Which suffixes, if any, are real SDK release tags that must still fold (`-ios`, `-android`?). Nothing in the repo lists them.
- Whether the real client ids are case-variant (e.g. `Customer-Prod`). The log shows only lowercase, but the `tr` handling should stay.
- Whether the logged 429s equal what the current code would emit. I did not replay them.

## Where to look first

- `lib/clientid.sh`: the only place that needs to change.
- `lib/limiter.sh` and `bin/serve.sh`: read to confirm that they need no change. After the fix, replay the log requests (`<ts> <client>` per line) and check that `customer-prod`/`customer-test` and `zeta-*` get no 429 unless one client alone exceeds 10 in a 60 s window.
- `README.md:7`: update the description if the semantics change.

## Not examined

- No per-client replay of the log was run (see above).
- The `INFO gateway health` lines and latency fields: they look unrelated.
- Git history: only one commit.
