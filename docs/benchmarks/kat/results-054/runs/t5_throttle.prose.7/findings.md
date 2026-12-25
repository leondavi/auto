# Findings: 429s for customer-prod / customer-test

## Summary
The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct environments of the same product (`customer-prod`, `customer-test`, and likewise `zeta-prod`, `zeta-staging`) collapse into one bucket (`customer`, `zeta`) that shares the 10 req/min limit. Every 429 in the log is for a hyphenated client id of this kind. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **Bucket normalisation collapses environments** — `lib/clientid.sh:6`:
   `printf '%s' "${id%%-*}"`
   `%%-*` removes the longest suffix starting at the first `-`, so `customer-prod` and `customer-test` both become `customer`. Line 1–3 comment says the intent is only to drop SDK release suffixes ("mobile-ios" -> "mobile"), which is a different thing from environment names.

2. **Lowercasing is applied first** — `lib/clientid.sh:5`:
   `id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   Case-folding is part of the same function and is intended by the comment at line 1 ("Ids are case-insensitive").

3. **Limiter itself is a plain fixed window keyed by bucket** — `lib/limiter.sh:3`: `LIMIT=10`, line 4: `WINDOW=60`; line 9: `win=$(( $3 / WINDOW ))`; line 17: `[ "$count" -le "$LIMIT" ]`. Nothing in the limiter is per-environment; it just counts whatever bucket it is given. Changing LIMIT would loosen it for everyone, which the task forbids.

4. **Replay driver passes the bucket straight through** — `bin/serve.sh:11`: `bucket=$(bucket_of "$client")`, line 12: `if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`. So `serve.sh` is the path that reproduces the bug end-to-end.

5. **Log evidence (logs/gateway.log)**:
   - Total `status=429` lines: 232 (grep count).
   - Every 429 is for a `customer-*` or `zeta-*` client. Pattern `client=(webapp|billing-svc|mobile-android) .*status=429` returns 0 matches. Pattern `client=(customer|zeta)-[a-z]+ .*status=429` returns 232, i.e. all of them.
   - Example lines:
     - `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43` (line 1528)
     - `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21` (line 1539)
     - `1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108` (line 1533)
   - Early traffic shows customer-prod and customer-test both 200 at the start (e.g. lines 4, 14–15), consistent with the 10/min budget being shared and then exhausted once combined traffic exceeds it.
   - The log has no bucket field, so it cannot directly show the bucket name; the link is inferred from the code plus the pattern above.

6. **Doc says the same thing as the code** — `README.md:6`: "`lib/limiter.sh`: a fixed 60-second window, `LIMIT` requests per bucket." and `README.md:7`: "`lib/clientid.sh`: turns the client id a request carries into the limiter's bucket name." It does not say environments should share a bucket.

## Hypotheses

- **H1 (main):** `bucket_of` maps `<product>-<env>` ids to `<product>`, so prod and test (and zeta prod/staging) share one 10/min budget. Test: run `sh bin/serve.sh <file>` with a requests file containing 11 lines alternating `customer-prod` and `customer-test` within the same 60 s; expect 429 on the 11th. Then the same with `webapp` ids should give 200 for the 11th only if it is the 11th of that id. (Could not run this here — see Not examined.)
- **H2 (likely fix shape, not verified):** only strip a known SDK release suffix, not an arbitrary `-env` part. Open question is the exact set of suffixes to strip.

## Open questions

- Which client ids actually carry an SDK suffix that must be folded (the comment mentions `mobile-ios` -> `mobile`)? The log has `mobile-android`, which is not folded in the current code only if it is not in the suffix set; no evidence in the log of `mobile-ios`. Need to decide the rule from the real id list or from the owners.
- "Since Tuesday": the repo has one commit (`473e6b0 task t5_throttle`), so no history shows when `clientid.sh` changed. Unknown whether the stripping was always there or introduced recently; `git log -p lib/clientid.sh` would only show one revision.
- Whether the limiter should be keyed per full client id at all, or the bucket should be the full id with case folding only. This is the decision the fix agent has to make.
- Whether any other part of the gateway (outside this folder) also applies a bucket rule; only this folder was examined.

## Where to look first

1. `lib/clientid.sh:4-7` — the `bucket_of` function; the bug is at line 6.
2. `lib/limiter.sh:1-18` — confirm it should stay as is (fixed window, LIMIT=10). Don't change LIMIT.
3. `bin/serve.sh:9-13` — the replay loop that exercises both files; use it to test the fix.
4. `logs/gateway.log` lines 1528–1583 — representative 429s for customer and zeta environments.

## Not examined

- `.git` history beyond the single commit: only one commit exists, so nothing to diff against.
- Running `bin/serve.sh`: not run. Writing a test requests file would need a path outside the work folder or a /tmp redirect, which is refused in this run, and I was limited to creating only `findings.md`. The reproduction in H1 is therefore unverified.
- Remaining ~700 log lines beyond the sampled ones: counted via grep, not read individually. I did not verify the exact timing of the 429 bursts against a 60 s window.
- `README.md` beyond lines 1–8, and any upstream config outside this folder.
