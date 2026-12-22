#!/bin/sh
# Exit 0 (and list them) when a ticket in inbox/ has no triage file yet; 1 otherwise.
waiting=0
for f in inbox/T-*.md; do
  [ -f "$f" ] || continue
  if [ ! -f "triage/$(basename "$f")" ]; then echo "$f"; waiting=1; fi
done
[ "$waiting" = 1 ]
