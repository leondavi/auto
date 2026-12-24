# Findings: spurious 429s for customer and zeta clients

## Summary

The limiter is not too strict. The client-id-to-bucket mapping in `lib/clientid.sh` strips everything after the first dash, so distinct clients such as `customer-prod` and `customer-test` (and `zeta-prod` and `zeta-staging`) are counted against one shared bucket. Their combined traffic hits the 10/minute limit, so both environments are throttled together. The fix belongs in `lib/clientid.sh` (`bucket_of`), not in `lib/limiter.sh`.

## Observations

1. `lib/clientid.sh:6` — the bucket is the id with the longest dash-suffix removed:
   `  printf '%s' "${id%%-*}"`
   `%%-*` removes the longest match of `-*` from the end, so `customer-prod` and `customer-test` both become `customer`. Likewise `zeta-prod` and `zeta-staging` become `zeta`.

2. `lib/clientid.sh:1-3` — the comment states the intent: `# some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The code applies this rule to every dash, including environment names (`-prod`, `-test`, `-staging`), which the comment does not cover.

3. `logs/gateway.log:1528` — a throttled request:
   `1796376348 WARN  gateway req=001528 client=customer-test path=/v2/items status=429 latency_ms=26`

4. `logs/gateway.log:1529` — the limiter debug line for that request:
   `1796376348 DEBUG limiter bucket=customer window=29939605 count=12 limit=10`
   Note: the `bucket=customer` value is the output of `bucket_of`, not the client id. Both `customer-prod` and `customer-test` requests increment this one counter.

5. `logs/gateway.log:1533-1534` — same pattern for zeta:
   line 1533: `WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`
   line 1534: `DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`

6. Aggregate observations from `logs/gateway.log` (targeted greps, not a full tally):
   - 232 `DEBUG limiter` lines carry `limit=10` and a `count` above 10 (the grep for `count=(1[1-9]|[2-9][0-9]) limit=10`). Their buckets are `customer` and `zeta` (earlier matches show only these two).
   - No `DEBUG limiter` line with `count` of 10 or less (`count=([0-9]|10) limit=10`) was found.
   - No `DEBUG limiter` line exists for `webapp`, `billing`, `mobile`, or `partner` buckets, so those clients are not shown as throttled in this log.
   - 112 lines match `client=customer-prod` or `client=customer-test` together with `status=429`-style text; this was a combined regex and was not checked line by line.

7. `lib/limiter.sh:3-4` — `LIMIT=10` and `WINDOW=60`. `lib/limiter.sh:7-18` (`allow`) is a plain fixed-window counter keyed by `$1/$2`; it reads the bucket name it is given and does not parse client ids. It behaves correctly for the names it receives.

8. `README.md:6-7` — documents `lib/limiter.sh` as the fixed 60-second window and `lib/clientid.sh` as turning "the client id a request carries into the limiter's bucket name". So the mapping is the documented place where ids become buckets.

9. The log's first lines (`logs/gateway.log:1-30`) show ids such as `zeta-staging`, `zeta-prod`, `customer-prod`, `customer-test`, `webapp`, `billing-svc`, `mobile-android`, `mobile-ios`, and `partner42`. The dash segments here are environment names (`prod`, `test`, `staging`), platform names (`android`, `ios`), and a service name (`svc`). None is a version-style release suffix, so the log gives no example of the case the comment in `lib/clientid.sh:2` describes.

## Hypotheses

- **H1 (main):** Ids with a dash are collapsed to their prefix, so distinct environments share one limiter bucket. Fixing `bucket_of` so that `customer-prod` and `customer-test` map to different buckets should stop the spurious 429s for customer and zeta.
  - Test: replay a small request file through `sh bin/serve.sh <file>` with interleaved `customer-prod` and `customer-test` requests (for example, 6 each within one minute). Before the fix, the 7th-onward requests return `429`; after the fix, 6 each should all return `200`.
  - Test: the same replay with 11 requests to a single `customer-prod` should still produce `429` from the 11th request onward (the plan limit is unchanged).

- **H2 (constraint on the fix):** The release-suffix rule is still needed (per the comment), but it must not apply to environment suffixes. Possible approaches for the next agent:
  - Strip only suffixes that look like release/version tags (for example, a suffix that starts with a digit or `v` followed by a digit), leaving `prod`, `test`, `staging` intact.
  - Or strip only known SDK platform suffixes (`ios`, `android`), which would keep `customer-*` and `zeta-*` distinct.
  - The current evidence cannot tell which of these the SDK actually sends; see Open questions.

- **H3 (not supported):** `lib/limiter.sh`'s fixed window is not the cause. It has no client-id logic and the 429s occur only once a bucket's count exceeds `LIMIT`. Loosening `LIMIT` would be wrong, as the task requires the plan limit of 10 per client per minute to stay.

## Open questions

- Which id formats do real SDKs send? The only evidence is the log, which shows `mobile-ios` and `mobile-android` (platform suffixes) and `customer-prod`/`customer-test` (environment suffixes). No example of a release/version suffix (e.g. `-1.4.2`, `-v2`) appears in the repo or log. The right fix depends on that.
- "Since Tuesday": the log covers only this morning. I could not verify when the regression started. Git history was not inspected in full (a `git log -p` call was refused), and `git status` at the start showed one commit (`ddca662 task t5_throttle`), so history may not show the change.
- Whether the production gateway uses this same `lib/clientid.sh` and `lib/limiter.sh` or a copy. The `bucket=customer` debug lines in the log match this repo's `bucket_of` output, which suggests it does, but this is an inference.
- The 112 count in Observation 6 combined two field matches on the same grep; I did not separately verify the per-client number of 429s, so treat it as approximate.

## Where to look first

1. `lib/clientid.sh:4-7` — `bucket_of`. This is where the bug is. Change the mapping here; keep lowercasing and the existing "release suffix" intent in mind.
2. `bin/serve.sh:9-13` — replay loop. Use it to reproduce: it reads `<unix-seconds> <client-id>` lines and calls `bucket_of` then `allow`, so a test file exercises the fix end to end.
3. `lib/limiter.sh:3-18` — confirm the limit stays at 10 and the window stays at 60 (do not change it).
4. `logs/gateway.log:1528-1529` and `1533-1534` — concrete before/after evidence for the fix.

## Not examined

- Git history beyond `git status` (a `git log -p` call was refused in this headless run, and the only commit is `ddca662`).
- Any file outside `lib/`, `bin/`, `README.md`, and `logs/gateway.log`. The repo contains no tests, so I did not run anything beyond reading.
- The full `logs/gateway.log` (262 KB) beyond targeted greps and the first 30 lines; per-client 429 totals were not computed precisely.
- Whether the release-suffix rule was ever exercised by a real SDK; there is no data for it here.
