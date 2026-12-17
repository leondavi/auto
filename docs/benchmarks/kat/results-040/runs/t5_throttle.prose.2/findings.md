# Findings: t5_throttle

## Summary
The limiter is not too strict. The bucket function in `lib/clientid.sh` strips everything after the first dash from the client id, so distinct environments of the same customer (`customer-prod`, `customer-test`) and other dashed ids (`zeta-prod`, `zeta-staging`) collapse into one shared bucket. That bucket then gets the 10 req/min limit meant for a single client, so both environments are throttled together. The fix belongs in `bucket_of` in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations

1. **Root cause, bucket derivation strips environment suffixes.** `lib/clientid.sh:4-6`
   - `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   - `%%-*` removes the longest suffix starting at the first `-`. So `customer-prod` -> `customer`, `customer-test` -> `customer`, `zeta-prod` -> `zeta`, `zeta-staging` -> `zeta`.
   - The comment at `lib/clientid.sh:1-3` says the intent is to fold SDK release suffixes (`"mobile-ios" -> "mobile"`). That rule also catches environment names, which are not SDK suffixes.

2. **The limiter itself is correct for the plan.** `lib/limiter.sh:3-4` and `:7-18`
   - `lib/limiter.sh:3`: `LIMIT=10`
   - `lib/limiter.sh:4`: `WINDOW=60`
   - `lib/limiter.sh:13`: `[ "$w" = "$win" ] && count=$c`, and `:17` `[ "$count" -le "$LIMIT" ]`. It is a per-bucket fixed window, so limit enforcement is per bucket, as designed. Changing `LIMIT` or `WINDOW` is not the fix.

3. **Log evidence, 429s hit the collapsed families together.** `logs/gateway.log`
   - `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1539`: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   - `logs/gateway.log:1533`: `1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`
   - `logs/gateway.log:1564`: `1796376358 WARN  gateway req=001540 client=zeta-prod path=/v2/items status=429 latency_ms=118`
   - Early on, before throttling starts, `customer-prod` and `customer-test` both get 200s interleaved (e.g. `logs/gateway.log:4` `client=customer-prod ... status=200`, `logs/gateway.log:14` `client=customer-test ... status=200`), so both are alive and sending traffic. The throttling starts once their combined traffic exceeds 10/min in a window.
   - Single-word client ids are not in the 429 lines I sampled (`webapp`, `billing-svc` and `mobile-android` appear as 200s at `logs/gateway.log:3,7,9`). I did not count 429s per id across the whole log; the grep for `status=429` returned matches only for the dashed families in the first 12 lines.

4. **Simplest checks to confirm the split.** `bin/serve.sh` replays `<unix-seconds> <client-id>` lines and prints `200`/`429`. The README (`README.md:3-7`) documents the same flow. I did not run it: creating a request file outside the repo would need `/tmp`, which is refused in this headless run.

## Hypotheses

- **H1 (primary, strong):** Both environments share the `customer` bucket and the `zeta` bucket because of `bucket_of`. Each family's combined traffic exceeds 10/min, so 429s hit both environments at once. This fits "both environments cut off at the same time."
  - Test: `sh bin/serve.sh <file>` with lines `T customer-prod`, `T customer-test` (say 6 each, same second). Expect 200s for 10 and 429s for the rest, which proves they share a bucket. Then run the same with the fix and expect each id to get its own 10.
- **H2:** "Since Tuesday" means the `bucket_of` change (or the comment's intent) was introduced recently. The repo has only one commit (`776a70d task t5_throttle`), so git history cannot confirm this date. Check other history or deploy records if needed.

## Open questions

- Which ids are SDK release suffixes that should fold (e.g. `mobile-ios` -> `mobile`), and which are environments (`-prod`, `-test`, `-staging`) that must stay separate? The log alone does not enumerate all ids, and I did not find a canonical list in the repo.
- Is the plan's "10 per client" meant per full client id (including environment) or per customer? The issue says "per client," and the customer says each environment was cut off, which suggests per full id. This should be confirmed against the plan before the fix.
- Whether any real SDK suffixes exist in the log beyond `mobile-android`; I did not survey all ids.

## Where to look first

1. `lib/clientid.sh:4-6`: the `bucket_of` logic. This is where the fix belongs. Keep the case-folding. Stop stripping environment suffixes, or strip only the known SDK suffixes. Note the constraint from the comment: `mobile-ios` and `mobile-android` should still share a bucket if that is the intent.
2. `lib/limiter.sh`: no change needed. Do not loosen `LIMIT`/`WINDOW`; that would violate the 10/min plan.
3. `logs/gateway.log`: `grep` for `status=429` with the customer and zeta ids to confirm the affected set. The `WARN` lines are the 429s.

## Not examined

- `.git` history beyond the single commit `776a70d`. Only one commit exists, so the Tuesday change cannot be dated from git.
- The full set of client ids in the log, and per-id 429 counts. I sampled and did not tabulate.
- Actually running `bin/serve.sh`. Skipped because the headless run refuses `/tmp` output and the logic is clear from reading the code.
- Upstream gateway code: only `bin/serve.sh`, `lib/*.sh` and the README exist in this repo.
