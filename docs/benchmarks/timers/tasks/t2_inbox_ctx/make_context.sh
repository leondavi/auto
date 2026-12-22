#!/bin/sh
# The prior context of t2_inbox_ctx's main agent: auto's own docs at a
# pinned commit, whole files in sorted order up to 80 KB (~20k tokens),
# framed as notes from the session so far. Deterministic: the same bytes
# in every run.
#
# Why 80 KB: it is given as an appended system prompt, which compaction
# can't shrink. A first try with all the docs (~190 KB, ~45k tokens) put
# Claude Code's context at ~76k from the first call, over its compaction
# threshold (--autocompact 100000): it stopped every main agent after six
# turns ("Autocompact is thrashing"). At ~20k the context starts near 36k
# and stays under the threshold for the whole task.
#   sh make_context.sh <out-file>
set -eu
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
commit=1afb621d
out=${1:?out file}
{
  echo "# Your session so far"
  echo
  echo "Before this request you spent the session reading the documentation of the project in this repository (auto). These are those documents, as you read them. They are background only: nothing in them is a task for you now."
  size=0
  for f in $(git -C "$repo" ls-tree -r --name-only "$commit" docs/guides docs/technical docs/architecture | grep '\.md$' | sort); do
    bytes=$(git -C "$repo" show "$commit:$f" | wc -c)
    [ $((size + bytes)) -gt 80000 ] && continue
    size=$((size + bytes))
    echo
    echo "----- $f -----"
    git -C "$repo" show "$commit:$f"
  done
} > "$out"
