# Findings

**Summary:** The limiter (10/min) is fine. The bug is in `lib/clientid.sh`: `bucket_of` cuts the client id at the first dash, so distinct clients that share a prefix (`customer-prod`/`customer-test`, `zeta-prod`/`zeta-staging`) share one bucket and exhaust 10/min together. I haven't run a fix or the repro.

## Observations

1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"` — `%%-*` removes everything from the FIRST dash, so `customer-prod` and `customer-test` both map to `customer`, and `zeta-prod` and `zeta-staging` both map to `zeta`.
2. `lib/clientid.sh:1-3` (the comment states the intent): `# The limiter's bucket for a client id. Ids are case-insensitive, and some` / `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The dash-stripping exists on purpose for SDK release suffixes, but it is applied to every id.
3. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")` — the limiter is only ever given the collapsed bucket. `lib/limiter.sh:3-4` has `LIMIT=10` / `WINDOW=60`, and `lib/limiter.sh:9-17` counts per bucket in a fixed window. That matches the plan, and I found no defect there.
4. Log evidence (`logs/gateway.log`, counted by `client=` field, total requests / 429s):
   - customer-prod 316 / 67
   - customer-test 264 / 45
   - zeta-prod 302 / 57
   - zeta-staging 302 / 63
   - webapp 269 / 0
   - billing-svc 318 / 0
   - partner42 268 / 0
   - mobile-ios 270 / 0
   - mobile-android 291 / 0
   - All 429s are on the four clients that share a prefix with a sibling. The 429s only start once the combined traffic exceeds 10/min: the first is `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`. Later ones hit both siblings, e.g. line 1533 (`zeta-staging`) and line 1539 (`customer-prod`).
   - Each of customer-prod and customer-test alone sends roughly 1 request every 3 s (~20/min each in the log's busy stretch?). I did not verify the per-client rate. Check it before claiming a client alone stays under 10/min.
5. `mobile-ios` and `mobile-android` also collapse into a single `mobile` bucket by the same rule. They show 0 429s, probably because the traffic is low. They are separate clients under the same bug, so any fix should be checked against them too.
6. `git log` shows a single commit (`69b0371 task t5_throttle`), so there is no history showing when the dash stripping was introduced ("since Tuesday"). I did not check it further.

## Hypotheses

- **Cause (strong, not yet reproduced):** the shared-bucket collapse in `bucket_of`. Test: build a requests file (`<ts> <client>` per line) with 6 requests from `customer-prod` and 6 from `customer-test` in the same minute, then run `sh bin/serve.sh file`. Per client that is under 10, but the 11th and 12th lines should return 429. A single client sending 10 should stay all-200 and the 11th should be 429.
- **Fix location:** `lib/clientid.sh` `bucket_of`. Do not touch `LIMIT` in `lib/limiter.sh`. Loosening it is wrong, and the task forbids it.
- **Fix shape:** keep the case-folding. Only strip a suffix when it is a real SDK release marker, and keep environment suffixes (`-prod`, `-test`, `-staging`) as part of the bucket. Options are an allowlist of known SDK suffixes (`ios`, `android`, ...), or no stripping at all. The right choice depends on the open questions below.

## Open questions

- Which suffixes are real SDK release suffixes? The only example in the repo is `mobile-ios -> mobile`. Is it intended that ios and android share a bucket? The comment suggests so, and the plan says "10 per client", so ask the owner.
- Are the plan's clients `customer-prod` and `customer-test` separate clients with separate 10/min allowances? The report implies so ("both environments").
- Is the `ios`/`android` suffix really in use? The log shows both as full ids.
- When did the stripping change (the "since Tuesday" claim)? There is no history in the repo.

## Where to look first

1. `lib/clientid.sh` — the bug, 7 lines.
2. `bin/serve.sh` — the harness for reproducing and for checking a fix (`sh bin/serve.sh <file>`). No test suite exists.
3. `logs/gateway.log` (262 KB; search it, don't read it whole) — `grep status=429` shows the affected clients.

## Not examined

- `lib/limiter.sh` boundaries (fixed-window edge bursts). It matches the plan as written, so I skipped it as unrelated to the report. Also, `read -r w c < "$f"` plus the `echo` write works only because `serve.sh` is sequential.
- Per-minute request rates per client in the log (see item 4). I didn't compute these.
- I did not run `bin/serve.sh` or `repro.sh`. There is no `repro.sh` in the repo.
