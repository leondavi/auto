# Findings

**Summary:** The limiter itself is correct (10/client/60 s). The bug is in how client ids become bucket names: `lib/clientid.sh` cuts everything after the *first* dash, so distinct clients like `customer-prod` and `customer-test` (and `zeta-prod`/`zeta-staging`, `mobile-ios`/`mobile-android`) share one bucket and their traffic adds up. Fix belongs in `lib/clientid.sh` (`bucket_of`), not in `lib/limiter.sh`.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` — `%%-*` strips from the first dash: `customer-prod` -> `customer`, `customer-test` -> `customer`, `zeta-prod`/`zeta-staging` -> `zeta`, `mobile-ios`/`mobile-android` -> `mobile`, `billing-svc` -> `billing`.
2. `lib/clientid.sh:1-3` — intent comment: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The rule is too broad: it treats any dash as a release suffix. Note the comment's own example claims mobile-ios and mobile should merge; whether that's correct is open (see questions).
3. `lib/limiter.sh:3` — `LIMIT=10`, `lib/limiter.sh:4` — `WINDOW=60`; logic at lines 7-18 is a plain fixed window and looks fine. Don't loosen it.
4. logs/gateway.log status counts per client (awk tally): 429s only for clients sharing a dash prefix: `customer-prod` 67, `customer-test` 45, `zeta-prod` 57, `zeta-staging` 63. No 429 for `webapp`, `partner42`, `billing-svc` (no sibling). `mobile-ios`/`mobile-android` also share a bucket but got no 429s in this log (lower combined rate, presumably) — still wrong by the same bug.
5. No client id in the log has a real release/version suffix (e.g. `mobile-ios-2.3`); all ids are of form `name` or `name-env/platform`.
6. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")` — only caller.

## Hypotheses
- Cause (high confidence): bucket collision from `${id%%-*}` (likely the Tuesday change). Test: build a requests file with 6 `customer-prod` + 6 `customer-test` within one minute; `sh bin/serve.sh file` currently returns 429 for the 11th/12th; after fix all 200. Also 11 `customer-prod` in a minute must still give one 429 (limit not loosened), and `CUSTOMER-PROD` must share a bucket with `customer-prod`.

## Open questions
- What exactly does a "release suffix" look like? Suggested fix: lowercase, then strip only a trailing version-like suffix (e.g. `-v?[0-9][0-9.]*` at end, `${id%-[0-9v]*}`-style with care), keeping the rest of the id intact. Whether `mobile-ios` vs `mobile-android` should be separate clients: the log/customer complaint implies env/platform suffixes are distinct clients; treat them as separate.
- No git history before `e21aad3` to confirm the Tuesday change.

## Where to look first
- `lib/clientid.sh` — the fix (line 6) and comment (lines 1-3).
- `bin/serve.sh` — to run repro tests (`sh bin/serve.sh <file>`; each line `<unix-seconds> <client-id>`).

## Not examined
- Every log line individually; only aggregated client/status counts. Health lines ignored.
