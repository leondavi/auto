# Findings

## Summary

lib/dates.sh rejects real December dates: valid_iso strips leading zeros and
splits the month and day in the wrong order, so the month check fails.

## Observations

1. valid_iso in lib/dates.sh takes the month and day apart in the wrong order
   and strips their leading zeros.
   - `lib/dates.sh:11`: `  m=${m#0}; d=${d#0}` (month and day are rewritten
     before the range checks)
   - `lib/dates.sh:13`: `    echo "ERROR dates: invalid date $1 (month $m)" >&2; return 1`
     (this is the error that rejects the December entries)
2. Half of the team export's entries were rejected on 2026-12-01.
   - `logs/remind.log:23`: `2026-12-01T07:00:02Z done: 3 reminders, 3 errors`
     (three accepted, three rejected)

## Hypotheses

- Swapping how valid_iso reads the month and day fields fixes the rejected
  dates. Test: run `sh bin/remind.sh imports/team-december.csv` after the change.

## Open questions

- Are the accepted reminders on the right days?

## Where to look first

- `lib/dates.sh`: valid_iso raises the error.

## Not examined

- `lib/import.sh`: not read in detail.
