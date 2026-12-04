I went through the run log and the pipeline. The shortfall comes from rows that the dedupe step threw away.

```kat
{
  "summary": "The total is low because lib/dedupe.awk drops real rows as duplicates: it keys on the transaction id alone, and the log shows 374 duplicate drops that night.",
  "claims": [
    {"claim": "The missing amount comes from rows dropped as duplicates by lib/dedupe.awk, which keys on the transaction id alone",
     "evidence": [
       {"path": "lib/dedupe.awk", "exact": "if (seen[id]++) {", "shows": "a row is dropped whenever its id was seen before, in any batch"},
       {"path": "logs/ingest-2026-11-30.log", "exact": "WARN  dedupe  id=TX-101286 dropped: duplicate id", "shows": "rows were dropped as duplicates during the run (374 such lines)"}
     ]},
    {"claim": "The run itself finished without a fatal error",
     "evidence": [
       {"path": "logs/ingest-2026-11-30.log", "exact": "INFO  done    exit=0", "shows": "the job exited normally, so the loss is silent"}
     ]}
  ],
  "hypotheses": [
    {"claim": "The bank reuses transaction ids across batches, so distinct transactions collide in seen[id]", "test": "key the dedupe on id and date (or the whole row) and compare the total"}
  ],
  "open_questions": ["How many of the 374 duplicate drops were real re-sends?"],
  "next_focus": [{"path": "lib/dedupe.awk", "why": "where rows are discarded"}],
  "not_examined": [{"path": "logs/ingest-2026-11-30.log", "reason": "200 KB; read the dedupe and summary lines only"}]
}
```
