# gateway

`sh bin/serve.sh <requests-file>` replays requests (one per line: `<unix-seconds> <client-id>`)
through the rate limiter and prints one status per line (`200` or `429`).

- `lib/limiter.sh`: a fixed 60-second window, `LIMIT` requests per bucket.
- `lib/clientid.sh`: turns the client id a request carries into the limiter's bucket name.
