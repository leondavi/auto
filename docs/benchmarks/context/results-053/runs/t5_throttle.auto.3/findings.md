# Findings: t5_throttle

**Summary:** The limiter itself is correct (10/min fixed window). The bug is in the bucket mapping: `bucket_of` cuts every client id at the *first* dash, so distinct clients that share a prefix (customer-prod + customer-test, zeta-prod + zeta-staging) share one 10/min bucket and get throttled at about half their plan. Fix belongs in `lib/clientid.sh`, not `lib/limiter.sh`.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"` removes everything from the first `-`. So `customer-prod` and `customer-test` both become `customer`, and `zeta-prod`/`zeta-staging` both become `zeta`.
2. `lib/clientid.sh:2-3` — the intent: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` That rule is far too broad: dashes are also part of real client names.
3. `lib/limiter.sh:3` — `LIMIT=10` and the window logic at lines 7-18 look right (per-bucket count, reset on each new 60 s window). Leave them alone (the task forbids loosening anyway).
4. 429 counts per client in logs/gateway.log (counted with awk): only clients that share a prefix get 429s: customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. The single-name clients webapp, partner42 and billing-svc get 0, and so do mobile-ios and mobile-android (they also merge into `mobile`, but their combined rate seems to stay under 10/min). Example log lines: `logs/gateway.log:4` `client=customer-prod`, `logs/gateway.log:14` `client=customer-test`.

## Hypotheses
- Cause (strongly supported): the prefix merge in obs. 1. To test, build a requests file of 6× `customer-prod` + 6× `customer-test` in the same minute and run `sh bin/serve.sh file`. Now the last 2 get 429; after the fix all 12 should get 200. Also check that 11× of one id in one minute still gives one 429, and that `Customer-Prod` gives the same bucket as `customer-prod` (lowercasing must stay).
- Suggested fix: keep the lowercasing and drop the first-dash truncation (bucket = full lowercased id). Or strip a suffix only when it really is an SDK release/version suffix, e.g. match `-[0-9]...` / `-v[0-9]...` with `${id%-*}` (last dash only). What the "release suffix" looks like is not shown anywhere in the repo.

## Open questions
- Should mobile-ios and mobile-android really share one bucket? The comment says yes ("mobile-ios" -> "mobile"), but platform names are not release suffixes. Product needs to decide. With the full-id fix they become separate clients.
- Git has a single commit, so the "since Tuesday" change can't be found in history.

## Where to look first
- `lib/clientid.sh` (the whole fix, 7 lines).
- `bin/serve.sh` to reproduce (input format `<unix-seconds> <client-id>`).

## Not examined
- Every 429 timestamp in the log, window by window. The per-client totals were enough. No repro.sh exists.
