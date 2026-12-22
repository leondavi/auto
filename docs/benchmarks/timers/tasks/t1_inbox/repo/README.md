# Support inbox

Tickets arrive in `inbox/` as `T-<n>.md`. Each one is triaged into `triage/<same file name>`:

```
label: <kind>/<area>
<one line: what the customer needs>
```

`LABELS.md` says which kind and area to use. `sh tools/pending.sh` exits 0 when a ticket in `inbox/` has no triage file yet (and lists them), 1 when none is waiting. The inbox closes when `inbox/CLOSED` appears.
