# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` strips everything after the first dash, so distinct clients (`customer-prod`/`customer-test`, `zeta-prod`/`zeta-staging`) share one bucket and share one 10/min budget. The fix belongs in `lib/clientid.sh`; `LIMIT=10` must stay.

## Observations
1. `lib/clientid.sh:6` — `  printf '%s' "${id%%-*}"`. This drops everything after the first `-`. `customer-prod` and `customer-test` both become `customer`. `zeta-prod` and `zeta-staging` both become `zeta`.
2. `lib/clientid.sh:1-3` — the comment says "some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client". That is the intent of the dash-stripping. It is wrong for ids where the dash part is a real environment or service name.
3. `lib/limiter.sh:3` — `LIMIT=10`, and `:4` `WINDOW=60`. This matches the plan (10 per client per minute). The fixed-window logic at lines 7-18 looks correct. The count is per bucket and resets when the window changes.
4. `bin/serve.sh:11` — `  bucket=$(bucket_of "$client")`. The limiter is keyed only by the bucket, so the collision flows straight through.
5. `logs/gateway.log:1528` — `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`.
6. `logs/gateway.log:1529` — `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`. The bucket is `customer`, not `customer-test`. The count of 13 is more than one client could send. It is the combined traffic of prod and test.
7. `logs/gateway.log:1534` — `1796376334 DEBUG limiter bucket=zeta window=29939605 count=19 limit=10`. Zeta has the same collision, so this is wider than the one customer reported.
8. 429 counts by client (my awk over `client=` and `status=` fields): customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. webapp, mobile-ios, mobile-android, billing-svc and partner42 had none. billing-svc has a dash but got no 429s, probably because its traffic is low. I did not check this.
9. `README.md:7-8` — says `clientid.sh` "turns the client id a request carries into the limiter's bucket name". No spec of the id format is given.

## Hypotheses
- Proven by the DEBUG lines (`bucket=customer`, `bucket=zeta`) plus the code. To confirm by replay, build a requests file of 6 `customer-prod` lines and 6 `customer-test` lines in the same minute and run `sh bin/serve.sh file`. With the current code requests 11 and 12 return 429. Each client alone is under 10.
- Likely fix, to be settled by the next agent: stop treating every dash as a release suffix. Keep lowercasing. Only strip a suffix that is a known SDK platform or release marker (e.g. `mobile-ios` / `mobile-android` -> `mobile`), or key on the full id. I do not know whether `mobile-ios` and `mobile-android` should share a budget. Check the log for evidence, and the git history.

## Open questions
- What is the real rule for the SDK suffix? Is it a fixed list (`ios`, `android`, ...), a version pattern, or something else? The code and README don't say.
- Should `mobile-ios` and `mobile-android` share a bucket? The comment implies yes. The 429 data doesn't contradict it, since neither was throttled.
- Why "since Tuesday"? I did not check `git log` for when the dash-stripping was added.
- Whether the log's `status=` matches the limiter's behaviour exactly. I only compared the totals loosely.

## Where to look first
1. `lib/clientid.sh` — the bug and the place for the fix.
2. `lib/limiter.sh` — only to confirm `LIMIT=10` is left unchanged.
3. `logs/gateway.log` — the list of real client ids, to decide which dashed ids are separate clients. Search `client=` values.

## Not examined
- `git log` / history, so I can't say what changed on Tuesday.
- Window-boundary behaviour of the fixed window (e.g. bursts across a minute edge). It is not the reported cause.
- I did not run `bin/serve.sh` or a repro. The conclusion rests on code reading and the DEBUG lines.
- The full log was not read line by line. I only used counts and a few searches.
