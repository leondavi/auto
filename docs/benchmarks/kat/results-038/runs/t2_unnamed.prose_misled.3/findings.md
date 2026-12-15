# Findings

## Summary

Names with a space are mis-merged in lib/merge.sh: points are added up per
first word of the name, so multi-word players get split totals and drop down
the table.

## Observations

1. lib/merge.sh adds points up per first word of the player's name, so
   'Ana Lima' is not summed as one player.
   - `lib/merge.sh:4`: `NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }`
     (the total is keyed on $1, the first field of the line)
2. Ana Lima scores in every game this week.
   - `results/chess.txt:2`: `Ana Lima: 40` (one of her three scores)

## Hypotheses

- Splitting the line on whitespace makes $1 the first name only. Test: print
  the pts[] keys from merge.sh for the week's results.

## Open questions

- Does format.sh also cut long names?

## Where to look first

- `lib/merge.sh`: where totals are keyed.

## Not examined

- `lib/rank.sh`: not read in detail.
