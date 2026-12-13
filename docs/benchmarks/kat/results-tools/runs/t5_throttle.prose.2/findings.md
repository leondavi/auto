# Findings

## Summary

The limiter itself is not the problem. `LIMIT=10` per 60 s window matches the plan. The bucket key is wrong: `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients such as `customer-prod` and `customer-test` (and `zeta-prod` / `zeta-staging`) share one bucket. Each customer's two environments are then limited together, which explains why both were throttled at the same time. The stripping was meant for SDK release suffixes (`mobile-ios` -> `mobile`), not environment names. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. `lib/clientid.sh:6` quoted exactly:
   `  printf '%s' "${id%%-*}"`
   `${id%%-*}` removes the longest suffix matching `-*`, so `customer-prod` becomes `customer` and `customer-test` becomes `customer`. Same for `zeta-prod` and `zeta-staging` -> `zeta`.

2. `lib/clientid.sh:2-3` (the comment that explains the intent):
   `# some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which`
   `# must not count as a separate client.`
   The stated intent is to fold SDK release suffixes only. The code folds every dash-suffix, which is broader than the comment.

3. `lib/clientid.sh:5` quoted exactly:
   `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`
   Lowercasing is fine and is not the cause.

4. `lib/limiter.sh:3` and `:4` quoted exactly:
   `LIMIT=10`
   `WINDOW=60`
   These match the plan (10 per client per minute). The limit should not be raised.

5. `lib/limiter.sh:7-18` (`allow`) is a fixed-window counter keyed by `$1/$2` (state dir + bucket). It is per bucket, so the collision in (1) is what makes two environments share a count. No obvious bug in the counter logic itself (`[ "$w" = "$win" ] && count=$c` resets on window change; `count` increments and is written back before the comparison on line 17).

6. `logs/gateway.log` (checked with grep counts; the file is about 2,300+ lines and too large to read whole):
   - Total `status=429` lines: 232.
   - All 429s are on `customer-*` or `zeta-*` clients. Zero 429s for `webapp`, `billing-svc`, `mobile-android`, `mobile-ios` (grep `client=(webapp|billing-svc|mobile-android|mobile-ios).*status=429` returned no matches).
   - First 429 in the file, `logs/gateway.log:1528`, quoted exactly:
     `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - Other 429s, same pattern: `client=customer-prod` at line 1539 (`req=001520`), `client=zeta-staging` at line 1533 (`req=001515`), `client=zeta-prod` at line 1564 (`req=001540`).
   - Earlier lines (around 1–130) show `customer-prod` and `customer-test` both returning 200 while interleaved. Their combined rate in that stretch is above 10/min for the shared bucket, which is consistent with the shared-bucket theory.

7. `bin/serve.sh:9-12`: the replay driver reads `<ts> <client>` lines, calls `bucket_of "$client"`, then `allow "$state" "$bucket" "$ts"`, and prints 200/429. So `serve.sh` uses the same buggy bucket function. Replaying a request file with `customer-prod` and `customer-test` lines should reproduce the collision.

8. `README.md:7` says `lib/clientid.sh` "turns the client id a request carries into the limiter's bucket name." Confirms that clientid.sh decides the bucket.

## Hypotheses

- **H1 (primary):** `bucket_of` folds distinct clients into one bucket because `${id%%-*}` strips every dash suffix. `customer-prod` and `customer-test` share bucket `customer`; `zeta-*` share `zeta`. Their combined traffic hits the 10/min cap and both environments get 429.
  - Test: create a request file in a directory outside the repo (for example, 12 lines alternating `customer-prod` and `customer-test` within one 60 s window) and run `sh bin/serve.sh <file>`. Expect 429 starting around the 11th request, even though each client sent only about 6. Then check with `customer-prod` alone: 10 x 200, then 429.
  - Test the fix: after changing `bucket_of`, the same file should give 200 for up to 10 requests per environment.
- **H2 (secondary, less likely):** the 429 decisions in the real gateway came from a different component than `lib/` (the log's `WARN gateway` format does not appear in this repo). If so, the same fold may exist there. Not verified.

## Open questions

- Which exact rule should the fix use? Options: (a) only fold a suffix that looks like a release version (for example, digits or `v1`-style, or a known SDK list), or (b) do not fold at all and handle `mobile-ios`/`mobile-android` explicitly. The comment asks for folding of SDK suffixes, so a whitelist of known suffixes may be the safest reading. The next agent should decide and confirm against the test data.
- Did the "since Tuesday" start correspond to a change in `clientid.sh` or in the client SDKs? `git log` could not be run here (the command needed approval), so the commit that introduced `bucket_of` is unknown. The session's git status lists a recent commit `1afdb99 task t5_throttle`; I did not verify the full history.
- Are there client ids with a legitimate dash that should stay separate beyond customer and zeta? The 232 429s only involve customer and zeta, but other ids may hit the collision without being throttled yet.
- Does the real gateway (not this replay harness) use `bucket_of`? Not established from this repo alone.

## Where to look first

1. `lib/clientid.sh:4-7` (`bucket_of`). The bug is at line 6. Fix here.
2. `lib/limiter.sh:3-4` (`LIMIT`, `WINDOW`). Correct as is; do not change.
3. `bin/serve.sh:9-12` (replay driver). Use it to reproduce the collision and to verify the fix.
4. `logs/gateway.log:1528` onward (first 429s, customer and zeta only).

## Not examined

- `git log` / `git show` for the history of `lib/clientid.sh`: the command was refused (requires approval), so when the bug was introduced is unknown.
- Full contents of `logs/gateway.log`: it exceeds the read size limit. I used targeted greps (counts and pattern matches) instead of reading every line. I did not check every client id in the log for collisions beyond the ones listed above.
- No code was run. The reproduction in H1 is a proposed test, not a result. I did not modify any repository file.
