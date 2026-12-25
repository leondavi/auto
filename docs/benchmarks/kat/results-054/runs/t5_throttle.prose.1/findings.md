# Findings: 429s for customer-prod / customer-test (and zeta-*)

- **Summary:** The limiter is not too strict. `lib/clientid.sh` maps every client id to the text before its first dash, so distinct clients such as `customer-prod` and `customer-test` (and `zeta-prod` and `zeta-staging`) share one bucket and one 10-per-minute quota. Their combined traffic gets throttled together. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. `lib/clientid.sh:6` — `printf '%s' "${id%%-*}"` strips everything from the first dash onward. So `customer-prod` and `customer-test` both become `customer`, and `zeta-prod` and `zeta-staging` both become `zeta`.
2. `lib/clientid.sh:2-3` — the comment says: `"mobile-ios" -> "mobile"`, which must not count as a separate client. That is the intent. It is also the rule that merges environments, since `-prod` and `-test` are suffixes of the same kind.
3. `lib/clientid.sh:5` — `id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`. Lowercasing is fine; no uppercase ids appear in the log (checked: 0 matches for an uppercase letter after `client=`).
4. `lib/limiter.sh:3` — `LIMIT=10`, matching the plan. `lib/limiter.sh:4` — `WINDOW=60`. The limiter applies `LIMIT` per bucket and the bucket is the only thing wrong.
5. `lib/limiter.sh:7-18` — `allow()` is a fixed window keyed on `bucket`. It is correct for what it is given: it counts per bucket, so the merged bucket is what throttles both environments.
6. `logs/gateway.log` — 232 lines contain `status=429`. Examples:
   - `logs/gateway.log:1528` — `client=customer-test ... status=429`
   - `logs/gateway.log:1539` — `client=customer-prod ... status=429`
   - `logs/gateway.log:1533` — `client=zeta-staging ... status=429`
   - `logs/gateway.log:1564` — `client=zeta-prod ... status=429`
   The 429s for `customer-*` and `zeta-*` interleave in the same window, which fits a shared bucket.
7. `logs/gateway.log:2-4` (first lines) — `customer-prod` and `customer-test` both appear as separate clients in the log, e.g. `client=customer-prod path=/v2/items status=200` on line 4 and `client=customer-test` on line 14. These are distinct clients in the input, so they should have separate quotas.
8. `README.md:6-7` — documents `lib/limiter.sh` as a fixed 60-second window and `lib/clientid.sh` as turning the client id into the bucket name. This confirms the bucket mapping is the designed step, not a side effect.

## Hypotheses

- **H1 (main):** The bucket collapse in `lib/clientid.sh:6` is the cause. Test: run the replay on a small input with `customer-prod` and `customer-test` alternating about 6 times each within one minute. Expected: about 2 of the 12 are 429 today. If the fix is right, all 12 are 200 under a limit of 10 per client. (Replay format is `<unix-seconds> <client-id>` per line, via `sh bin/serve.sh <file>`; the log is NOT in that format, so convert it first, e.g. `awk` on the log.)
- **H2 (fix direction):** Keep the stripping of a release suffix only for known SDK suffixes (e.g. `-ios`, `-android`) rather than the first dash generally, or strip only a trailing version-like segment. This is a design choice; the comment says the intent is the release suffix, so the next agent should check whether `mobile-ios` / `mobile-android` should still merge into `mobile`. Be careful not to make the limiter looser than 10 per client: a client should map to one bucket, and `mobile-ios` vs `mobile-android` both mapping to `mobile` is the existing rule.
- **H3 (no change needed in limiter):** `lib/limiter.sh` needs no change. Its per-bucket logic is correct.

## Open questions

- Which clients should share a quota? The intent in the comment is that a release suffix (after a dash) should not split a client. Is `-prod` / `-test` / `-staging` meant to be a separate client? The report implies yes (customer-prod and customer-test are separate environments and should each get 10/min).
- Whether `mobile-ios` and `mobile-android` should share one bucket (`mobile`) is not settled by the log. Log shows `mobile-ios` and `mobile-android` as separate clients; the comment only mentions `mobile-ios -> mobile`.
- The report says "since Tuesday". I could not check the git history (see below), so I cannot tie the change to a specific commit.

## Where to look first

- `lib/clientid.sh:4-7` — `bucket_of()`; the stripping on line 6 is the defect.
- `lib/clientid.sh:1-3` — the comment that states the intended rule; the fix should keep its intent (release suffix does not split a client) without merging environments.
- `lib/limiter.sh:3-4` — confirm LIMIT and WINDOW; no change expected.
- `bin/serve.sh:9-12` — the replay loop that calls `bucket_of` then `allow`; use this to reproduce.

## Not examined

- Git history: `git log -- lib/` was refused (needs approval in this headless run), so I could not see the commit that introduced the bucket rule or confirm the "since Tuesday" change. Next agent can run `git log -p -- lib/clientid.sh` if allowed.
- Full replay of `logs/gateway.log` through `bin/serve.sh`: not done. The log is in a different format than the replay input, so it needs conversion first.
- The non-429 traffic from other clients (`webapp`, `billing-svc`, `partner42`, `mobile-android`, `mobile-ios`, `zeta-*`, `customer-*`) was not counted per window. Only the 429 lines were sampled.
