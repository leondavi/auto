# Findings: excess HTTP 429s

**Summary:** The limiter is not too strict. The bug is in how the bucket name is built. `bucket_of` cuts the client id at the *first* dash, so separate clients that share a prefix use one bucket and share one limit of 10. customer-prod and customer-test both become `customer`, and zeta-prod and zeta-staging both become `zeta`. The fix belongs in `lib/clientid.sh`. `LIMIT=10` in `lib/limiter.sh` should stay as it is.

## Observations
1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`. `%%-*` removes everything from the first dash onward. Examples: `customer-prod`→`customer`, `customer-test`→`customer`, `zeta-prod`/`zeta-staging`→`zeta`, `billing-svc`→`billing`, `mobile-ios`/`mobile-android`→`mobile`.
2. `lib/clientid.sh:2-3`: `# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which` / `# must not count as a separate client.` The intent is to strip a *release suffix*. The code strips any dash suffix, so it also removes parts of real client names.
3. Every 429 in `logs/gateway.log` belongs to a client whose name shares a prefix with another client (computed with awk over `status=429`): customer-prod 67, customer-test 45, zeta-prod 57, zeta-staging 63. webapp, partner42, billing-svc, mobile-ios and mobile-android got 0.
4. `lib/limiter.sh:3`: `LIMIT=10`. This matches the plan. The fixed-window logic (`lib/limiter.sh:7-18`) looks correct.
5. Log lines look like `1796374802 INFO  gateway req=000002 client=customer-prod path=/v2/items status=200 latency_ms=36` (`logs/gateway.log:4`).

## Hypotheses
- Cause (strongly supported): shared buckets from the first-dash cut. To test it, replay the log through the limiter with `awk '/client=/{split($5,a,"=");print $1, a[2]}' logs/gateway.log` and feed the output to `sh bin/serve.sh <file>`. Compare the results before and after the fix. The awk output can't be written to a file in this sandbox; the next agent may need a repro file inside the repo.
- Fix direction: keep lowercasing. Strip only a real release/version suffix, and keep `customer-prod`, `customer-test`, `zeta-prod`, `zeta-staging` and `billing-svc` as separate buckets. What a "release suffix" looks like is not documented here. Possibly a version like `-1.2.3` or `-v2`; check git history and the comment. Simplest safe option: use the full lowercased id, or strip only a trailing `-<digits/version>` pattern. Note that the comment's own example says `mobile-ios -> mobile` is intended, so whether mobile-ios and mobile-android should share a bucket is ambiguous (see open questions).

## Open questions
- Taken per client per 60 s window, some clients go above 10 in the log (max per minute: partner42 16, customer-test 16, webapp 12). Yet webapp and partner42 got no 429s. So the production gateway that wrote the log may not behave exactly like this repo's limiter (different window alignment or code version?). This doesn't change the diagnosis, but don't expect an exact replay match.
- Should `mobile-ios` and `mobile-android` count as one client? The comment says yes, but in practice they look like distinct platforms. They got no 429s either way.
- "Since Tuesday": `git log` shows only one commit (`3f79203 task t5_throttle`), so no history explains when the change was made.

## Where to look first
- `lib/clientid.sh` contains the bug (line 6).
- `bin/serve.sh` is the harness for replaying requests to verify the fix.
- `lib/limiter.sh` needs no change. Do not raise LIMIT.

## Not examined
- I did not replay the full log through `bin/serve.sh`, because I couldn't create a request file. I did not do a detailed per-window comparison with the logged statuses.
