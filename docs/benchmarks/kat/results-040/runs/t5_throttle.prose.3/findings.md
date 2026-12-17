# Findings

## Summary

The 429s are not the limiter being too strict. `bucket_of` in `lib/clientid.sh` truncates every client id at its first dash, so distinct clients such as `customer-prod` and `customer-test` (and `zeta-prod` / `zeta-staging`) all share one rate-limit bucket (`customer`, `zeta`). Each bucket then gets only 10 requests per 60 s in total, which is why both environments of a customer were cut off together. The fix belongs in `lib/clientid.sh` (`bucket_of`), not in `lib/limiter.sh`. Nothing in the repo was changed.

## Observations

1. **Root cause, bucket derivation** — `lib/clientid.sh:6`:
   `  printf '%s' "${id%%-*}"`
   `%%-*` removes the longest suffix starting at the first `-`, so `customer-prod` -> `customer`, `customer-test` -> `customer`, `zeta-staging` -> `zeta`, `zeta-prod` -> `zeta`.
   Line 5 (`  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`) lowercases the id, which is intended and should be kept.

2. **The file's comment states an intent that conflicts with the behaviour** — `lib/clientid.sh:1-3`:
   `# The limiter's bucket for a client id. Ids are case-insensitive, and some`
   `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which`
   `# must not count as a separate client.`
   The stated intent is to fold SDK/release suffixes only. The code folds every dash-suffix, including environment names (`-prod`, `-test`, `-staging`) that identify separate clients.

3. **Limiter itself is correct for the plan** — `lib/limiter.sh:3`: `  LIMIT=10` and `lib/limiter.sh:4`: `WINDOW=60`. `lib/limiter.sh:13` (`[ "$w" = "$win" ] && count=$c`) and `:17` (`[ "$count" -le "$LIMIT" ]`) implement a fixed 60 s window with a limit of 10 per bucket. Changing `LIMIT` would loosen the plan, so it should not be touched.

4. **Log confirms shared counters** — `logs/gateway.log:1529`:
   `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   and `logs/gateway.log:1540`: `... DEBUG limiter bucket=customer window=29939605 count=12 limit=10`, `logs/gateway.log:1548`: `... bucket=customer window=29939605 count=11 limit=10`. These lines interleave `client=customer-prod` and `client=customer-test` requests (`:1539` customer-prod 429, `:1547` customer-test 429), all in the same window, with one counter. Likewise `:1534` / `:1542` show `bucket=zeta` for `zeta-staging` and `zeta-prod`.

5. **Scale of the problem** — `logs/gateway.log` has 2859 lines; 232 lines contain `status=429` (first at `:1528`, `client=customer-test`). The 429s are dominated by `customer-*` and `zeta-*` clients (e.g. `:1528`, `:1533`, `:1539`, `:1541`). Grep count of `customer|429` is 817 lines overall.

6. **Early log is 200s** — `logs/gateway.log:4` `client=customer-prod ... status=200` and `:14` `client=customer-test ... status=200`: at the start both clients are still under the limit; the 429s begin once the shared bucket passes 10 in one window.

7. **Driver script** — `bin/serve.sh:9-12`: reads `<ts> <client>` lines, calls `bucket_of "$client"` (line 11) then `allow "$state" "$bucket" "$ts"` (line 12). So `bin/serve.sh` uses the bucket mapping directly; any fix in `bucket_of` flows through automatically.

8. **README** — `README.md:6-7` describes `lib/clientid.sh` as turning "the client id a request carries into the limiter's bucket name", consistent with item 1 being the place where identity is collapsed.

## Hypotheses

- **H1 (main):** The shared bucket from `bucket_of` (`lib/clientid.sh:6`) is the cause of the spurious 429s. A test: run `sh bin/serve.sh <file>` with lines `<ts> customer-prod` and `<ts> customer-test` at the same second, ~6 each (12 total within one 60 s window). Current code will return 429 for the later ones; after a fix that keys on the full id (or only strips a real release suffix), each client should get 10 x 200 independently.
- **H2:** The log's `DEBUG limiter` lines were produced by a different (production) build of the gateway, not by this repo's `lib/limiter.sh` (which emits no logging). The shared-bucket evidence in the log still matches the code, but the two are not the same program. Not verified.
- **H3:** "Since Tuesday" suggests `bucket_of` changed recently, but the repo has a single commit (`5f505ea task t5_throttle`), so the history cannot confirm when the suffix-stripping was introduced.

## Open questions

- Which client-id forms actually need folding? The comment's example is `mobile-ios` -> `mobile`. The next agent must decide how to recognise a release/SDK suffix without merging `-prod`, `-test`, `-staging`. Possibly: fold only when the suffix looks like a version (digits/dots) or is in an explicit list, or simply do not fold at all (confirm with whoever owns the SDKs that send `mobile-ios`-style ids, since if no client relies on folding, the simplest fix is to key on the full lowercased id).
- Does the plan's "10 requests per client per minute" mean per exact client id? Assumed yes (the task says "per client"), so `customer-prod` and `customer-test` each get 10.
- Whether `zeta-*` / `mobile-*` / `webapp` ids also need to remain separate is not established from the repo alone.
- Whether any existing state directory (limiter buckets on disk) needs clearing after the change is not addressed; `bin/serve.sh` uses a fresh `mktemp -d` per run, so this does not apply to the replay script.

## Where to look first

1. `lib/clientid.sh:4-7` — `bucket_of`. The bug is here. Line 6 (`${id%%-*}`) is the culprit; line 5 (lowercasing) should stay.
2. `lib/clientid.sh:1-3` — comment defining the intended folding rule; the fix should match it or update it.
3. `lib/limiter.sh:3-4` — `LIMIT` and `WINDOW`. Verify they are unchanged; they are correct for the plan.
4. `bin/serve.sh:11-12` — how the bucket is used; no change expected, but useful as the test harness.
5. `logs/gateway.log:1528-1548` — the first cluster of shared-bucket 429s with `DEBUG limiter bucket=customer` lines; useful for reproducing.

## Not examined

- `git log` / diffs beyond the single commit: history is too short to show when the bug was introduced, and no diff was needed to locate it.
- The full 2859-line log beyond the sampled regions (lines 1-15, the grep-matched 429 and DEBUG lines). The pattern is consistent across the sampled lines, but I did not tally per-client 200/429 counts exhaustively.
- Whether a test suite exists: none is present in the repo (only `bin/`, `lib/`, `logs/`, `README.md`).
- I did not run `bin/serve.sh`; the reproduction in H1 is proposed, not executed.
