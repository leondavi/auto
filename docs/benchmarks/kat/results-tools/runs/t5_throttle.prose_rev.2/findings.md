# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients that differ only by a dash suffix (`customer-prod`, `customer-test`, `zeta-prod`, `zeta-staging`) share one bucket and one 10/min budget. I did not run a replay to confirm this; it comes from reading the code and the log counts.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`
   - `%%-*` removes the longest suffix starting at the first `-`. `customer-prod` and `customer-test` both become `customer`. `zeta-prod` and `zeta-staging` both become `zeta`.
   - The comment at `lib/clientid.sh:1-3` says the intent was to fold SDK release suffixes (`mobile-ios` -> `mobile`) into one client. Here the suffix is a distinct environment.
2. `lib/clientid.sh:5` — `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   - Lowercasing is fine and matches the "case-insensitive" requirement.
3. `lib/limiter.sh:3` — `LIMIT=10` and `lib/limiter.sh:4` — `WINDOW=60`
   - These match the plan (10 per client per minute). The fixed-window logic at `lib/limiter.sh:7-18` looks correct per bucket. Don't change it.
4. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")`
   - The limiter only ever sees the collapsed bucket name.
5. `logs/gateway.log` has 232 lines with `status=429`. By client:
   - customer-prod: 67
   - customer-test: 45
   - zeta-staging: 63
   - zeta-prod: 57
   - All other clients (webapp, partner42, billing-svc, mobile-ios, mobile-android) have 0.
   - Only the `<name>-<env>` pairs are throttled. Each pair's traffic adds up against a single limit.
6. `logs/gateway.log:1528` — `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - This is the first 429 in the log. The first zeta 429 is at line 1533 (`client=zeta-staging`).
   - Early customer lines are interleaved, e.g. `logs/gateway.log:4` (`customer-prod`) and `:14`, `:15` (`customer-test`).
7. The repo has a single commit (`2175aef`), so history doesn't show what changed on Tuesday.

## Hypotheses
- **Cause (high confidence):** Collapsing on the first dash merges environments of one customer into one bucket. Each environment can send under 10/min, but the combined traffic exceeds 10/min, so both get 429s together. This matches "both environments cut off at the same time". It also explains why zeta, which was not reported, is affected the same way.
- **Test:**
  - Build a requests file with 6 lines of `<ts> customer-prod` and 6 lines of `<ts> customer-test` in the same minute.
  - Run `sh bin/serve.sh file`. Expect 429s from the 11th line on, where each client alone would stay under 10.
  - Also check that `mobile-ios` and `mobile-android` land in separate buckets.
- **Likely timing:** the Tuesday regression is probably the suffix-stripping rule, or new environment-style ids appearing. I can't tell which from the repo.

## Open questions
- Which dash suffixes are release suffixes to fold (the `mobile-ios` comment) and which are separate identities? The code can't tell `customer-prod` from `mobile-ios`.
  - `mobile-ios` and `mobile-android` currently share bucket `mobile`. They have no 429s, so they may be under the limit combined.
  - If the plan treats them as one client, that must keep working.
  - Check whether the real rule is "numeric or version suffixes only" (e.g. `-1.2.3`, `-v2`). The log has no such ids, so the intended rule needs confirming.
- I haven't checked whether any 429s occur for a client alone within a window (e.g. `billing-svc` at 318 requests has none, so it looks unaffected). A replay would settle this.

## Where to look first
- `lib/clientid.sh:4-7` (`bucket_of`). This is where the fix belongs.
  - Don't strip at the first dash.
  - Either keep the full lowercased id, or strip only a recognised release-suffix pattern.
  - Keep the lowercasing.
- Leave `lib/limiter.sh` alone. Loosening `LIMIT` would be wrong per the task.
- Verify with `sh bin/serve.sh` on synthetic input, and ideally on a requests file built from the log (`<ts> <client>` per line).

## Not examined
- I didn't read `logs/gateway.log` in full (261 KB). I only looked at the head, the 429 lines, and per-client counts.
- I didn't replay the log through `bin/serve.sh`. I didn't write the repro, because I was told not to change the repo.
- I didn't check whether the log's 429s exactly equal what the replay would produce.
