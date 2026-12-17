# Findings

**Summary:** The limiter is not too strict. `bucket_of` in `lib/clientid.sh` cuts every client id at the first dash, so `customer-prod` and `customer-test` share one bucket named `customer`, and `zeta-prod` and `zeta-staging` share `zeta`. Each pair has to fit 10 requests/min together, which explains the simultaneous 429s. The fix belongs in `lib/clientid.sh`. `LIMIT=10` must stay as it is.

## Observations (most important first)

1. `lib/clientid.sh:6`: `  printf '%s' "${id%%-*}"`
   - `%%-*` removes everything from the FIRST dash onward, so `customer-prod` and `customer-test` both become `customer`.
   - The comment at `lib/clientid.sh:1-3` says the intent was only to fold release suffixes: "some SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which must not count as a separate client". The code strips any dash suffix, not just release suffixes.
   - `lib/clientid.sh:5`: `  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')`. The lowercasing is correct and not part of the problem.

2. The limiter's own debug lines in `logs/gateway.log` show the merged buckets. Only two bucket names appear in them: `customer` (112 lines) and `zeta` (120 lines).
   - `logs/gateway.log:1528`: `1796376330 WARN  gateway req=001511 client=customer-test path=/v2/items status=429 latency_ms=43`
   - `logs/gateway.log:1529`: `1796376330 DEBUG limiter bucket=customer window=29939605 count=13 limit=10`
   - `logs/gateway.log:1539`: `1796376342 WARN  gateway req=001520 client=customer-prod path=/v2/items status=429 latency_ms=21`
   - `logs/gateway.log:1540`: `1796376342 DEBUG limiter bucket=customer window=29939605 count=12 limit=10`
   - `logs/gateway.log:1533-1534`: `client=zeta-staging ... status=429` followed by `bucket=zeta window=29939605 count=19 limit=10`. This is the same bug on a client pair the customer never mentioned.

3. Per-client totals and 429s in the log, counted with awk over `req=` lines:

   | client | requests | 429s |
   |---|---|---|
   | customer-prod | 316 | 67 |
   | customer-test | 264 | 45 |
   | zeta-prod | 302 | 57 |
   | zeta-staging | 302 | 63 |
   | billing-svc | 318 | 0 |
   | mobile-android | 291 | 0 |
   | mobile-ios | 270 | 0 |
   | partner42 | 268 | 0 |
   | webapp | 269 | 0 |

   - All 232 429s (Grep count of `status=429`) belong to the four clients in the two colliding pairs. No other client is ever throttled.
   - Each pair is about 600 requests over roughly 15 minutes, so about 40 per minute at 10 per minute. That fits the observed rate of about 40% rejected.

4. `lib/limiter.sh:3-4`: `LIMIT=10` and `WINDOW=60`. The limiter is a fixed window that counts per bucket (`lib/limiter.sh:7-18`) and looks correct.
   - `lib/limiter.sh:2`: `# The plan says 10 per client per minute. (Ops asked whether 10 is too strict.)`. Raising `LIMIT` would hide the symptom and loosen the plan, so don't do it.

5. `bin/serve.sh:11`: `  bucket=$(bucket_of "$client")`. The bucket name comes only from `bucket_of`, so this is the single place client ids are mapped. `README.md:7` says `lib/clientid.sh` "turns the client id a request carries into the limiter's bucket name".

## Hypotheses

- Cause (high confidence, not yet run): the `%%-*` suffix strip in `lib/clientid.sh:6`.
- Why it started "Tuesday": the git history has a single commit (`f3f4bc3`), so I can't tell when `clientid.sh` changed. Most likely the dash-stripping went in around then, or the `-prod`/`-test` and `-staging` client ids were first used around then.
- How to test:
  1. Build a requests file with 10 lines of `<ts> customer-prod` plus 10 lines of `<ts> customer-test`, all within the same 60 s window.
  2. Run `sh bin/serve.sh <file>`. Today it prints 429 for the last 10 lines. After the fix it should print 200 for all 20.
  3. Also check that 11 requests from one id in one window still give 10×200 and then 429.

## Open questions

- Which ids carry a "release suffix" that really should merge? The code comment only gives `mobile-ios` → `mobile`.
  - In this log, `mobile-android` and `mobile-ios` would merge into `mobile`, but neither is ever throttled. About 561 requests over about 15 minutes is roughly 37 per minute combined, yet no 429s appear. I have not explained why.
  - The mobile pair may be fine because the rate is spread out, but I didn't verify this.
  - The mobile and `billing-svc` lines have no limiter DEBUG lines, so the log probably only prints these on 429s.
  - Check this before deciding the fix. If `mobile-ios` and `mobile-android` are really separate clients, they were also being merged wrongly.
- What is a "release suffix", concretely? I saw no evidence of a version format (for example `-v2` or `-1.4.0`) in the log. Whoever fixes this has to choose a rule. Options:
  - strip only a recognised release pattern such as `-v?[0-9][0-9.]*`;
  - use no stripping and an explicit alias map;
  - key on the full lowercased id, which is the simplest and safest. This keeps `LIMIT` at 10 per client id and loosens nothing.
- Whether any real SDK ids with suffixes exist outside this log. I couldn't check.

## Where to look first

1. `lib/clientid.sh:4-7`: the whole function and its comment. This is where the fix goes.
2. `bin/serve.sh:9-13`: the replay harness, for reproducing before and after. `sh bin/serve.sh <file>` works with no setup.
3. `logs/gateway.log` (262 KB): search it, don't read it whole. Use `status=429` and `limiter bucket=`.

## Not examined

- `.git` internals and the sample hooks: there is only one commit, so there is no history to diff.
- I didn't run `bin/serve.sh` or build a reproduction. The task limited me to read-only investigation, so the cause comes from reading the code and the log.
- The log's non-request lines (`health ok upstreams=4 p99_ms=...`) and latency data: not relevant to the 429s.
- Whether timestamps at window boundaries cause extra 429s in the fixed-window design: not examined, since the per-client counts already explain the 429s.
