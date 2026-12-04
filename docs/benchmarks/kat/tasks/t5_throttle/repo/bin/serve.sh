#!/bin/sh
# Replay requests through the rate limiter: one status per input line.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
. "$here/lib/clientid.sh"
. "$here/lib/limiter.sh"
state=$(mktemp -d)
trap 'rm -rf "$state"' EXIT
while read -r ts client; do
  [ -n "$ts" ] || continue
  bucket=$(bucket_of "$client")
  if allow "$state" "$bucket" "$ts"; then echo 200; else echo 429; fi
done < "${1:?requests file}"
