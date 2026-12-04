# Fixed-window rate limiter: at most LIMIT requests per bucket per 60 s.
# The plan says 10 per client per minute. (Ops asked whether 10 is too strict.)
LIMIT=10
WINDOW=60

# allow <state-dir> <bucket> <unix-seconds>: exit 0 when the request fits.
allow() {
  f="$1/$2"
  win=$(( $3 / WINDOW ))
  count=0
  if [ -f "$f" ]; then
    read -r w c < "$f"
    [ "$w" = "$win" ] && count=$c
  fi
  count=$((count + 1))
  echo "$win $count" > "$f"
  [ "$count" -le "$LIMIT" ]
}
