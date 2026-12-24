# Findings

## Summary
The 429s are not caused by the limiter's limit (10/min is applied correctly). The bug is in the client-id-to-bucket mapping: `bucket_of` strips everything after the first dash, so `customer-prod` and `customer-test` (and `zeta-prod`/`zeta-staging`) are counted against one shared bucket. Two environments that should each get 10/min together get 10/min total, and the log shows exactly that. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **Root cause: `lib/clientid.sh:6`**
   ```
   printf '%s' "${id%%-*}"
   ```
   `${id%%-*}` removes the longest suffix matching `-*`, so `customer-prod` -> `customer`, `customer-test` -> `customer`. The header comment (`lib/clientid.sh:2-3`) says the intent is only to drop an SDK *release* suffix (`"mobile-ios" -> "mobile"`), but the code drops every dash-suffix, including environment names. The comment and the code disagree; the code is wrong for environments.

2. **Limiter itself is per-bucket and correct for the plan: `lib/limiter.sh:3`**
   ```
   LIMIT=10
   ```
   and `lib/limiter.sh:4` `WINDOW=60`. The fixed-window logic (`lib/limiter.sh:7-18`) keys state on `$1/$2` (state dir / bucket), so whatever bucket name it receives is the unit of limiting. Nothing in the limiter merges clients; the merge happens upstream in `bucket_of`.

3. **Log confirms the shared bucket.** Debug lines from the limiter, e.g. `logs/gateway.log:1529`:
   ```
   1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10
   ```
   and `logs/gateway.log:1540`:
   ```
   1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10
   ```
   Both `customer-test` (req 001511) and `customer-prod` (req 001520) hit the same bucket `customer` in the same window `29939605`, with the count continuing to climb across both environments.

4. **All throttling is on the two dashed families.** Counting `WARN ... status=429` lines in `logs/gateway.log`: 232 total (`grep -c status=429` over the file), of which 112 are `client=customer*` and 120 are `client=zeta*`. No other client id (webapp, billing-svc, mobile-*, partner42) has a 429 in the log. The 232 limiter DEBUG lines and 232 429s match up.

5. **Example first throttle, `logs/gateway.log:1528-1529`:**
   ```
   1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43
   1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10
   ```
   Preceded by normal 200s for `customer-prod` (`:1525`-ish, req 001508) and `customer-test` (req 001509), so both environments were actively sending when the shared bucket filled.

6. **Log format note:** the log line order is `client=<id> path=... status=<code>` (client before status). Pattern searches must respect that.

## Hypotheses

- **H1 (strong, supported by the log):** the 429s for `customer-prod`/`customer-test` are because they share bucket `customer`, which fills at 10/min combined. Same for `zeta-*`. Test: after changing `bucket_of` so that environment suffixes are kept (see Where to look), replay the same requests (`sh bin/serve.sh <requests-file>`) and confirm `customer-prod` and `customer-test` each get up to 10/min independently. Also verify `mobile-ios` and `mobile-android` still collapse to `mobile` if that is the intended SDK-suffix behaviour (that is the only case the comment asks to merge; it is unclear whether `mobile-*` should merge at all — see Open questions).
- **H2 (ruled out-ish):** limiter is too strict. Ruled out by the arithmetic: each bucket receives its own 10/min as configured; the bucket that throttles is the one that aggregates two environments. Limiter constants match the plan (10/min).
- **H3 (not checked):** case-folding in `bucket_of` (`tr 'A-Z' 'a-z'`, `lib/clientid.sh:5`). Looks harmless for the reported ids (all lowercase in log), but it means `Customer-Prod` and `customer-prod` share a bucket, which is correct by the header's stated intent.

## Open questions

- What is the intended bucket key? Two plausible designs: (a) bucket = full client id (`customer-prod`, `customer-test`, `mobile-ios`, `mobile-android` all separate); (b) strip only a known SDK release suffix (e.g. a version/`-ios|-android` allowlist or a pattern that matches only release-looking tails), so environment names survive. The header comment says the purpose is "some SDKs append a release suffix after a dash" — it does not say which suffixes. The next agent should pick a rule that keeps `mobile-ios` -> `mobile` only if that is the documented intent, and does not collapse `customer-*` or `zeta-*`.
- Whether "since Tuesday" lines up with a change: the repo has a single commit (`555f039 task t5_throttle`), so git history cannot show when `bucket_of` was introduced. Not established.
- Whether the log's `window=29939605` value and the `count=` values are computed by `lib/limiter.sh` itself: the DEBUG lines are not produced by the code in this repo (`bin/serve.sh` prints only 200/429, no debug output). The log is from a different (production) gateway build, so its exact bucket logic may differ from `lib/clientid.sh`. Treat the log as evidence of the symptom, not proof that this repo's code is what ran.

## Where to look first

1. `lib/clientid.sh:4-7` — `bucket_of`. The only line that merges `customer-prod` and `customer-test`. Change the suffix stripping here; do not change `LIMIT`.
2. `lib/clientid.sh:1-3` — header comment. States the intended merge rule (release suffix only). The code does not implement that rule as written; the comment is the spec to follow.
3. `lib/limiter.sh:3-4` — `LIMIT=10`, `WINDOW=60`. Correct per plan; do not loosen. Leave alone.
4. `bin/serve.sh:9-12` — replay loop; uses `bucket_of` then `allow`. Use this with a small requests file to verify the fix (`sh bin/serve.sh <file>`; lines are `<unix-seconds> <client-id>`).
5. `README.md:7` — says `lib/clientid.sh` "turns the client id a request carries into the limiter's bucket name", i.e. the mapping is the intended single point of change.

## Not examined

- `.git` history beyond `HEAD`: only one commit, so no blame/diff on when `bucket_of` changed.
- Whole log (262 KB) read in sample only: I used targeted grep counts for `status=429`, `client=customer`, `client=zeta`, and `limiter bucket=`. I did not scan every line for other anomalies (e.g. health lines, upstream errors), and did not check the `latency_ms` or `path` fields.
- No files were modified. No tests were run; the fix has not been verified.
