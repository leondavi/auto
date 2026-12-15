# Findings: t5_throttle

**Summary:** The limiter itself (LIMIT=10, 60 s fixed window) is fine. The bug is in client-id → bucket mapping: `bucket_of` cuts everything after the first dash, so different clients like `customer-prod` and `customer-test` (and `zeta-prod`/`zeta-staging`) share one bucket of 10/min. Fix belongs in `lib/clientid.sh`. Nothing has been changed yet.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` — `%%-*` drops everything from the **first** dash on, so `customer-prod`, `customer-test` → `customer`; `zeta-prod`, `zeta-staging` → `zeta`; `billing-svc` → `billing`; `mobile-ios`, `mobile-android` → `mobile`.
2. `lib/clientid.sh:2-3` — `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` — the stated intent is to strip an SDK *release suffix*, but the code strips any dash segment, including parts of real client names. (The comment's own example is questionable too: ios vs android look like platforms, not releases.)
3. `lib/limiter.sh:3` — `LIMIT=10` and `lib/limiter.sh:4` — `WINDOW=60`: these match the plan. Don't change them.
4. The log backs this up (awk over `logs/gateway.log`, window = int(ts/60)). Only clients whose names contain a dash and share a prefix with another client get 429s. Almost all of their 429s came while that client's own count in the window was still ≤10:
   - customer-prod: 67 × 429, 64 of them within its own limit
   - customer-test: 45 × 429, all 45 within its own limit
   - zeta-prod: 57 × 429, 57 within limit; zeta-staging: 63 × 429, 63 within limit
   - webapp, billing-svc, partner42, mobile-ios, mobile-android: 0 × 429
   - Example: `logs/gateway.log:1528` — `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
5. In my window math, the highest per-window counts for the merged buckets were customer 20, zeta 21, mobile 19.

## Hypotheses
- Cause (strongly supported): prefix collapsing in `bucket_of`. Fix: key the bucket on the full lowercased id (keep the case-insensitivity). If SDK release suffixes really need stripping, strip only a real release pattern (e.g. a trailing `-v1.2.3` / `-<digits…>`), never an arbitrary dash segment. Test: replay with `sh bin/serve.sh <file>` using lines `<ts> customer-prod` ×10 and `<ts> customer-test` ×10 in one minute. Every line should give 200, and an 11th `customer-prod` should give 429.
- Possibly "since Tuesday" = when the `%%-*` stripping was added. git history has only one commit, so I can't confirm that.

## Open questions
- Is any SDK release-suffix stripping still needed, and what does a release suffix actually look like? The log shows no versioned ids, only the 9 ids listed above. Are mobile-ios and mobile-android meant to be one client? Probably not; treat them as separate unless told otherwise.
- Mismatch: with my int(ts/60) windows, some single ids exceed 10 in a window (partner42 16, customer-test 16, mobile-android 14, webapp 12) but the log shows no 429 for them, and the merged mobile bucket (19) got none either. So the production gateway's window alignment or algorithm may differ from `limiter.sh`, or the log is synthetic. This doesn't change the conclusion, but don't use the log as an exact oracle for `serve.sh` output.

## Where to look first
- `lib/clientid.sh` — the bug and the fix.
- `bin/serve.sh` — the harness for checking the fix (`sh bin/serve.sh <requests-file>`, input `<unix-seconds> <client-id>`).
- `lib/limiter.sh` — leave it alone (already matches the plan).

## Not examined
- I did not run `serve.sh`, because a requests file would have to be created and only findings.md may be written. The next agent should replay a file built from the log (`$1` ts, `client=` value).
- I did not check the window alignment differences in the log any further.
