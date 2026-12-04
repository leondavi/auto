I read the log and the date code. The validation in lib/dates.sh gets the month and day wrong.

```kat
{
  "summary": "lib/dates.sh rejects real December dates: valid_iso strips leading zeros and splits the month and day in the wrong order, so the month check fails.",
  "claims": [
    {"claim": "valid_iso in lib/dates.sh takes the month and day apart in the wrong order and strips their leading zeros",
     "evidence": [
       {"path": "lib/dates.sh", "exact": "m=${m#0}; d=${d#0}", "shows": "month and day are rewritten before the range checks"},
       {"path": "lib/dates.sh", "exact": "echo \"ERROR dates: invalid date $1 (month $m)\" >&2; return 1", "shows": "this is the error that rejects the December entries"}
     ]},
    {"claim": "Half of the team export's entries were rejected on 2026-12-01",
     "evidence": [
       {"path": "logs/remind.log", "exact": "done: 3 reminders, 3 errors", "shows": "three accepted, three rejected"}
     ]}
  ],
  "hypotheses": [
    {"claim": "Swapping how valid_iso reads the month and day fields fixes the rejected dates", "test": "run sh bin/remind.sh imports/team-december.csv after the change"}
  ],
  "open_questions": ["Are the accepted reminders on the right days?"],
  "next_focus": [{"path": "lib/dates.sh", "why": "valid_iso raises the error"}],
  "not_examined": [{"path": "lib/import.sh", "reason": "not read in detail"}]
}
```
