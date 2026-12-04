#!/bin/sh
# "Name: points" lines -> "name<TAB>points". Comments (#) and blank lines are skipped.
tab=$(printf '\t')
sed -e '/^[[:space:]]*#/d' -e '/^[[:space:]]*$/d' \
    -e 's/[[:space:]]*$//' \
    -e "s/^[[:space:]]*\(.*[^[:space:]]\)[[:space:]]*:[[:space:]]*\([0-9][0-9]*\)$/\1$tab\2/"
