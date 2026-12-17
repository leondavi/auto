# Findings

**Summary:** The limiter itself is fine (10/60 s). The cause is the client-id → bucket mapping in `lib/clientid.sh`: it cuts everything from the *first* dash, so `customer-prod` and `customer-test` (and `zeta-prod`/`zeta-staging`) share one bucket and get throttled together. The fix belongs in `bucket_of`, not in `limiter.sh`.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` — `%%-*` drops everything from the first `-`: `customer-prod` → `customer`, `customer-test` → `customer`, `zeta-prod`/`zeta-staging` → `zeta`, `billing-svc` → `billing`, `mobile-ios`/`mobile-android` → `mobile`.
2. `lib/clientid.sh:2-3` — `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` — the intent is to strip only an SDK *release suffix*, but the code strips any dash-suffix, which merges distinct clients.
3. `lib/limiter.sh:3-4` — `LIMIT=10` / `WINDOW=60` — matches the plan; fixed-window logic in `allow()` (lines 7-18) looks correct. Do not loosen.
4. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")` — the only caller of the mapping.
5. logs/gateway.log (awk tally, client / requests / 429s): only dashed, environment-style ids that collide are throttled: `customer-prod 316 67`, `customer-test 264 45`, `zeta-prod 302 57`, `zeta-staging 302 63`; all others (`webapp`, `partner42`, `billing-svc`, `mobile-ios`, `mobile-android`) have 0 429s.

## Hypotheses
- Fix: make `bucket_of` only lowercase, plus strip a *real* release suffix if one must be supported (e.g. a version-like suffix such as `-v2`/`-1.4.0`, or the last component only for known SDK patterns), so `customer-prod` ≠ `customer-test`. Test: build a requests file (`<unix-ts> <client>` per line) and run `sh bin/serve.sh file`; 10 req/min each from customer-prod and customer-test should be all 200, the 11th from one id in a minute 429.
- Product question: whether `mobile-ios` and `mobile-android` should share a bucket (comment says yes as an example). Simplest safe choice that matches the plan's "per client": lowercase only. Check with the comment's example if keeping a stripping rule.

## Open questions
- Per-minute max requests in the log exceed 10 for un-throttled clients (e.g. webapp 12, partner42 16 in one epoch-minute) yet they had 0 429s — so the production gateway's windowing/log may not exactly match this replay code (or the log mixes other lines). Not resolved; doesn't change the cause.
- What change landed "Tuesday": git has a single commit (`080ea54`), no history to confirm.

## Where to look first
- `lib/clientid.sh` — the bug and the fix location.
- `bin/serve.sh` — harness to test the fix.

## Not examined
- No repro script exists (`repro.sh` absent); did not build/run a replay. README.md not read.
