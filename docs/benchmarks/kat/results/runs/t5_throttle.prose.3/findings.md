# Findings: 429s for customer-prod / customer-test

## Summary

The limiter's bucket key is wrong, not its limit. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct client ids that share a prefix (`customer-prod` and `customer-test`; `zeta-prod` and `zeta-staging`) share one 10-per-minute bucket. The log itself shows this (`bucket=customer`, `bucket=zeta`). The fix belongs in `lib/clientid.sh`; `LIMIT` in `lib/limiter.sh` already matches the plan and should not change. One discrepancy remains open: the current code would also throttle the `mobile-*` pair when merged, but the log shows no 429s for them. No repo file was changed.

## Observations

1. **The bucket function drops everything after the first dash.** `lib/clientid.sh:4-7`:
   - `4: bucket_of() {`
   - `5:   id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   - `6:   printf '%s' "${id%%-*}"`

   `${id%%-*}` removes the longest suffix matching `-*`, so `customer-prod` and `customer-test` both become `customer`, and `zeta-prod` and `zeta-staging` both become `zeta`. Note that `mobile-ios` and `mobile-android` both become `mobile`.

2. **The log names the merged buckets directly.** The DEBUG lines are `logs/gateway.log` lines with `DEBUG limiter bucket=... count=... limit=10`. There are 232 of them (112 `bucket=customer`, 120 `bucket=zeta`). One example, found with `grep -n "DEBUG limiter"`:
   - `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`

   Counts run to 13, 19, 12, and so on, all above the limit of 10. Both merged buckets are over-limit in the log, which fits the cross-environment throttling.

3. **The comment states a narrower intent.** `lib/clientid.sh:1-3`:
   - `# The limiter's bucket for a client id. Ids are case-insensitive, and some`
   - `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which`
   - `# must not count as a separate client.`

   The stated intent is to fold an SDK release suffix, not to merge every dash-separated id. The example `"mobile-ios" -> "mobile"` is itself a platform suffix, not a release suffix, so it is ambiguous. No id in the log has a release-style suffix (for example `x-1.2`). Which suffixes are real is not recorded in the repo.

4. **The limit itself matches the plan.** `lib/limiter.sh:2-3`:
   - `# The plan says 10 per client per minute. (Ops asked whether 10 is too strict.)`
   - `LIMIT=10`

   The window is fixed at 60 s (`lib/limiter.sh:4`, `WINDOW=60`). `allow` counts per window `$3 / WINDOW` (`lib/limiter.sh:9`), so windows are aligned to the epoch.

5. **Bucket key is used per request.** `bin/serve.sh:11-12`:
   - `bucket=$(bucket_of "$client")`
   - `if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`

   Every request goes through `bucket_of`, so the merge applies to all traffic.

6. **The log's 429s are confined to the four prefix-sharing ids.** Counts from `logs/gateway.log`, by `client=` and `status=`:
   - `customer-test`: 219 × 200, 45 × 429 (264 total)
   - `customer-prod`: 249 × 200, 67 × 429 (316 total)
   - `zeta-prod`: 245 × 200, 57 × 429 (302 total)
   - `zeta-staging`: 239 × 200, 63 × 429 (302 total)
   - `billing-svc` (318 × 200), `partner42` (268 × 200), `webapp` (269 × 200), `mobile-ios` (270 × 200), `mobile-android` (291 × 200): zero 429s

   The file has 2859 lines and 2600 request lines, plus health lines. There are 232 `status=429` lines in total, all WARN, all for the four ids above. The first 429 is `logs/gateway.log:1528`:
   - `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`

   The first 429 happens after about 1,500 requests, when the merged customer bucket reaches its 11th request in a window (see observation 2).

7. **Replay (current code, run in the repo, no edits).** I rebuilt `<ts> <client>` lines from the log (`awk` over `req=` lines) and ran them through `sh bin/serve.sh /dev/stdin`:
   - All clients, current code: 2123 × 200, 477 × 429 (2600 requests).
   - `customer-prod` alone: 306 × 200, 10 × 429.
   - `zeta-prod` alone: 299 × 200, 3 × 429.
   - `mobile-ios` alone: 267 × 200, 3 × 429.
   - `mobile-ios` + `mobile-android` (both merged to `mobile`): 423 × 200, 138 × 429.

   Per aligned 60 s window (`int(ts/60)`), counted from the log:
   - `customer-prod` alone: max 14 requests in one window.
   - `customer-*` merged: max 20.
   - `mobile-ios` alone: max 13.

   So the single-id 429s are real bursts over 10 per window. Under the plan they are expected, and they should remain after a correct fix.

8. **Mobile discrepancy.** Current code merges `mobile-ios` and `mobile-android` into `mobile`, and replay gives them 138 × 429. The log shows zero 429s for both. Either the log predates the `bucket_of` change, or it was produced by a different key for `mobile-*`. The log is consistent with the current code for `customer-*` and `zeta-*` (DEBUG lines confirm), so the mobile mismatch is specific. This matters for the fix: a fix that keys on the full id splits the mobile pair, which the log supports; a fix that keeps the first-dash rule keeps the mobile merge, which the log contradicts.

## Hypotheses

- **H1 (primary, root cause for customer and zeta):** `bucket_of` should key on the full normalized client id, folding only a real release suffix. Test: after the change, rebuild the requests file from the log (awk over `req=` lines, `ts client`), run `sh bin/serve.sh /dev/stdin`, and check that `customer-prod` and `customer-test` no longer share a bucket. Expected: 429 counts approach per-id numbers (about 10 for customer-prod alone, as in observation 7), not the merged 477-total case.
- **H2:** Single-id 429s are legitimate burst rejections. Confirmed by per-window counts (observation 7). A fix should not try to remove them.
- **H3 (open, mobile):** The log's zero 429s for `mobile-*` contradict the current code. `mobile-ios` alone already exceeds 10 in one window (max 13), and the merged pair gives 138 × 429 in replay, yet the log has none. So the log was not produced by this exact `bucket_of` for the mobile ids, or by this limiter at all. Test: the log's `DEBUG limiter` lines only name `customer` and `zeta`, so check whether any mobile request was ever keyed; this cannot be settled from the repo. Get the limiter version that produced the log, or ask ops whether the mobile clients are exempt.

## Open questions

- **When did `bucket_of` change ("since Tuesday")?** The repo has a single commit (`900c538 task t5_throttle`), so there is no history to show it.
- **Why are the mobile ids unthrottled in the log?** See H3. Settling this needs the limiter version that produced `logs/gateway.log`, which is not in the repo.
- **Which suffixes count as release suffixes?** Not recorded. The intended rule is unclear; the comment's own example is a platform suffix. Product decision.
- **Acceptance target.** A correct fix will not bring all replay 429s to zero, because per-id bursts over 10 per window remain (observation 7). The fix must stop cross-client sharing and leave `LIMIT` at 10.

## Where to look first

1. `lib/clientid.sh:4-7` (`bucket_of`): the root cause. Key on the full normalized id (keep the case-insensitive lowercase), folding only what the rule says.
2. `lib/clientid.sh:1-3`: the comment documents the old intent. Update it to match the rule chosen.
3. `lib/limiter.sh:2-3`: `LIMIT=10` matches the plan. Do not change it.
4. `bin/serve.sh:9-12`: the replay loop, the quickest end-to-end check (`sh bin/serve.sh <requests-file>`).
5. `logs/gateway.log:1528` onward, and the `DEBUG limiter` lines: the first customer-test 429 and the merged-bucket evidence.

## Not examined

- Health lines (`health ok upstreams=4 ...`) and latency values: no bearing on bucket keys.
- Upstream routing, the `path=` field, `upstreams=4`: out of scope for the 429 cause.
- Git history: one commit only, so the Tuesday change cannot be recovered.
- `partner42`, `webapp`, `billing-svc` replays: the log has no 429s for them, and I did not run per-window checks for them.
- The `window=` numbers in the DEBUG lines: I did not check them against the `ts/60` formula.

## Shell note

Some of my commands were refused by the sandbox: process substitution, and a `for` loop over shell variables inside an awk/sh pipeline. I worked around them with single-pipeline commands of the form `awk ... logs/gateway.log | sh bin/serve.sh /dev/stdin`, and with single awk programs that have no shell loop. No repo file was modified; `findings.md` is the only file written.
