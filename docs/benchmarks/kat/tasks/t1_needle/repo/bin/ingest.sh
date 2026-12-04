#!/bin/sh
# Nightly ingest: batch files -> out/totals.txt
# Usage: sh bin/ingest.sh <batch-dir> [out-dir]
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
src=${1:?usage: ingest.sh <batch-dir> [out-dir]}
out=${2:-$here/out}
mkdir -p "$out"
log=${INGEST_LOG:-/dev/stderr}

cat "$src"/*.csv \
  | awk -f "$here/lib/clean.awk" \
  | awk -f "$here/lib/parse.awk" 2>>"$log" \
  | awk -f "$here/lib/dedupe.awk" 2>>"$log" \
  | awk -f "$here/lib/sum.awk" > "$out/totals.txt"
