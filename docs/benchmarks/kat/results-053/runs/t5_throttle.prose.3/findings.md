# Findings

## Summary
The limiter itself is correct (10 per bucket per 60 s fixed window). The cause is in `lib/clientid.sh`: `bucket_of` strips everything after the first dash, so every client id with a dash collapses into its prefix. `customer-prod` and `customer-test` therefore share one bucket, as do `zeta-prod` and `zeta-staging`, which gives them a combined 10 requests/min. The fix belongs in `lib/clientid.sh`, not in `lib/limiter.sh`.

## Observations (most important first)

1. `lib/clientid.sh:6` — the bucket derivation:
   `  printf '%s' "${id%%-*}"`
   `%%-*` removes the longest suffix starting at the first `-`. Input `customer-prod` yields `customer`, and `customer-test` also yields `customer`. Both envs hit one counter.

2. `lib/clientid.sh:2-3` — the stated intent:
   `# some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which`
   `# must not count as a separate client.`
   The comment says the stripping is for release suffixes. It does not distinguish a release suffix from an environment name, which is the root of the bug. The comment's own example (`mobile-ios` -> `mobile`) is a platform name, not a release suffix, so the comment and the example disagree.

3. `lib/clientid.sh:5` — `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')` lowercases the id before stripping. Case folding is fine; it is not the cause.

4. `bin/serve.sh:11-12` — the replay calls the bucket function, then the limiter:
   `  bucket=$(bucket_of "$client")`
   `  if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi`
   The bucket function is used as-is, so any fix in `clientid.sh` flows through here.

5. `lib/limiter.sh:3` — `LIMIT=10`, and `lib/limiter.sh:4` — `WINDOW=60`. These match the plan (10 per client per minute). Ops' "limiter too strict" theory is not supported: the limit is right, the bucket key is wrong.

6. `lib/limiter.sh:16-17` — the increment happens before the check:
   `  echo "$win $count" > "$f"`
   `  [ "$count" -le "$LIMIT" ]`
   Rejected requests also consume the window count. This is probably intended for a fixed window, but it means a client that is over the limit keeps counting. Not the cause of the reported 429s; see Hypotheses.

7. `logs/gateway.log` — the 429s are confined to the two dashed families that collapse:
   - First 429: `1528:1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `1533:1796376334 WARN  gateway req=001515 client=zeta-staging path=/v2/orders status=429 latency_ms=108`
   - `1539:1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   - `1540`-range also shows `client=zeta-prod ... status=429`.
   A search for `client=(webapp|partner42|billing-svc|mobile-ios|mobile-android) path=\S+ status=429` returned **no matches**. Every 429 in the log is for a `customer-*` or `zeta-*` client. Single-word ids (`webapp`, `partner42`) are never throttled.
   Log has 232 lines containing `status=429` (lines 1528 through about 2857, sampled by the search output).

8. Client ids seen in the log: `zeta-staging`, `zeta-prod`, `customer-prod`, `customer-test`, `billing-svc`, `mobile-android`, `mobile-ios`, `webapp`, `partner42`. Dash-containing ids are `zeta-*`, `customer-*`, `billing-svc`, `mobile-*`. Collisions under the current function: `customer-prod`/`customer-test` -> `customer`; `zeta-prod`/`zeta-staging`/`zeta-*` -> `zeta`; `mobile-ios`/`mobile-android` -> `mobile`; `billing-svc` -> `billing`.

## Hypotheses

- **H1 (primary, strongly supported):** Bucket collapse in `bucket_of` causes the 429s. Test: replace the bucket function with a plain lowercase of the full id (drop the `%%-*` strip) and replay the same request stream. Expect 429s for `customer-*` and `zeta-*` to fall to only the requests that exceed 10/min per full id, and the `customer`/`zeta` 429s to disappear. To replay the log, extract `<unix-seconds> <client-id>` pairs (the log's first field is the timestamp; the client is the `client=` field) into a requests file and run `sh bin/serve.sh <file>`. Note the request file must live outside the repo since only `findings.md` may be created.

- **H2 (secondary, design question):** Whether any suffix stripping is wanted at all. The `clientid.sh` comment says some SDKs append release suffixes. If that is real, the strip should only remove a version-like suffix (e.g. digits/dots), not any dash suffix. No log evidence was found of such a suffix (no id in the log has a version-like tail), so this is inferred from the comment only.

- **H3 (minor):** `lib/limiter.sh:16-17` counts denied requests. Not the cause of "throttled more than the plan allows" as reported, because the bucket collapse alone accounts for it. It would only matter if the fix is expected to let a client recover quickly after being over the limit.

## Open questions

- The report says throttling began "since Tuesday", but the log only covers this morning. No deploy, config, or change history was found in the repo (single commit `bf0bbaf task t5_throttle`), so the date of the bucket change is unknown. Whether `clientid.sh` was edited on Tuesday could be checked with `git log -p -- lib/clientid.sh`, but the repo has only one commit.
- Whether `mobile-ios` and `mobile-android` should share a bucket (per the comment) or be separate (per the plan's "per client") was not resolved. The plan is per client; the comment's example is ambiguous. Ask ops/product if it matters.
- Whether `billing-svc` should be `billing` is also unclear: "svc" is a service suffix, not an environment or release suffix.

## Where to look first

1. `lib/clientid.sh:4-7` — `bucket_of`. Fix goes here. The strip on line 6 is the bug.
2. `lib/clientid.sh:1-3` — the comment describing intent; update it to match whatever the fix does.
3. `bin/serve.sh:11` — the only caller of `bucket_of`; confirm nothing else depends on the stripped form.
4. `lib/limiter.sh:3-4` — the limit and window; they are correct and should not be loosened.
5. `logs/gateway.log:1528` onward — example 429 lines for `customer-test` and `zeta-staging`.

## Not examined

- `lib/limiter.sh` beyond the lines above: it is short and its arithmetic (`win=$(( $3 / WINDOW ))`, `count` reset on window change) looked correct on reading. Not executed.
- The full log: I searched for 429s and client names, and sampled lines; I did not check per-minute request counts per family, so I did not compute the exact minute where each collapsed bucket first exceeded 10. That would confirm the timing but is not needed to establish the cause.
- I did not run `bin/serve.sh`. Replaying would need a requests file written outside the repo, and writing outside the repo was not permitted. The conclusion rests on reading the code plus the log's 429 pattern, not on a replay.
- No git history beyond the single commit.
