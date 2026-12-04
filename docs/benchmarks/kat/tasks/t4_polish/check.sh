#!/bin/sh
# Hidden check for t4_polish. Usage: check.sh <work-dir>. Exit 0 = notes.md
# follows STYLE.md and covers exactly the six user-facing fragments.
set -u
w=${1:?work dir}
f="$w/notes.md"
[ -s "$f" ] || { echo "FAIL: notes.md missing or empty"; exit 1; }
fail=0
no() { echo "FAIL: $1"; fail=1; }

[ "$(sed -n 1p "$f")" = "# Release 4.2.0" ] || no "first line is not '# Release 4.2.0'"
heads=$(grep '^#' "$f" | tr '\n' '|')
[ "$heads" = "# Release 4.2.0|## Added|## Changed|## Fixed|" ] || no "headings are: $heads"
last=$(grep -v '^[[:space:]]*$' "$f" | tail -n 1)
[ "$last" = "Thanks to 4 contributors." ] || no "last line is: $last"
n=$(grep -c '^- ' "$f")
[ "$n" -eq 6 ] || no "$n bullets, expected 6"

# each section holds the right items (case-insensitive key words)
section() { awk -v h="## $1" '$0 == h { on = 1; next } /^#/ { on = 0 } on && /^- /' "$f"; }
has() { section "$1" | grep -qiE "$2" || no "$1 has no bullet about '$2'"; }
has Added 'csv'; has Added 'dark'
has Changed '100'
has Fixed 'time ?zone'; has Fixed 'emoji'; has Fixed 'safari'

# internal items, handles, PR numbers, backticks, TODO
grep -qi 'runner\|middleware\|refactor' "$f" && no "mentions an internal fragment"
grep -q '@\|#[0-9]\|`\|TODO' "$f" && no "has a handle, PR number, backtick or TODO"

# each bullet: <= 16 words, capital first letter, ends with a full stop
grep '^- ' "$f" | while IFS= read -r b; do
  t=${b#- }
  w=$(printf '%s\n' "$t" | wc -w | tr -d ' ')
  [ "$w" -le 16 ] || echo "FAIL: $w words: $t"
  case "$t" in [A-Z]*.) ;; *) echo "FAIL: not capitalised or no full stop: $t" ;; esac
done | grep . && fail=1

[ "$fail" = 0 ] && echo "PASS"
exit "$fail"
