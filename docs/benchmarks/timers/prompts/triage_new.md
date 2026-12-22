---
description: Triage the pending tickets of the support inbox
---
Triage every ticket in `inbox/` (files `T-<n>.md`) that has no file with the same name in `triage/` yet. For each one, write `triage/<same file name>` with exactly two lines:

```
label: <kind>/<area>
<one line: what the customer needs>
```

Choose the kind and area by `LABELS.md`. Don't change tickets that already have a triage file, and don't touch anything else. If no ticket is waiting, change nothing.

Reply in one line: which tickets you triaged, or "nothing to triage".
