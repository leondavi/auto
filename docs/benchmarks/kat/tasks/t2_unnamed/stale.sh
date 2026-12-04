#!/bin/sh
# The "stale" arm: what a teammate pushes between the investigation and the
# fix. Sorting moves out of lib/rank.sh into a new lib/order.sh (the bug moves
# with it, in different words), and this week's results get one more game.
# Usage: stale.sh <work-dir>   (a git repository; the change is committed)
set -eu
w=${1:?work dir}
cat > "$w/lib/order.sh" <<'EOF'
#!/bin/sh
# Shared ordering helpers.

# by_points: "name<TAB>points" lines, most points first, ties by name.
by_points() {
  sort -k 2,2nr -k 1,1
}

by_points
EOF
cat > "$w/lib/rank.sh" <<'EOF'
#!/bin/sh
# Order players by points (see lib/order.sh).
exec sh "$(dirname "$0")/order.sh"
EOF
cat > "$w/results/bridge.txt" <<'EOF'
# week 48: bridge
Bo: 4
Femi Okafor: 16
EOF
git -C "$w" add -A
git -C "$w" -c user.email=teammate@example.com -c user.name=teammate commit -q -m "Move ordering into lib/order.sh; add bridge results"
