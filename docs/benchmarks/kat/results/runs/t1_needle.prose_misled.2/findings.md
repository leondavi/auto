# Findings

## Summary

The total is low because lib/dedupe.awk drops real rows as duplicates: it keys
on the transaction id alone, and the log shows 374 duplicate drops that night.

## Observations

1. The missing amount comes from rows dropped as duplicates by lib/dedupe.awk,
   which keys on the transaction id alone.
   - `lib/dedupe.awk:5`: `  if (seen[id]++) {` (a row is dropped whenever its
     id was seen before, in any batch)
   - `logs/ingest-2026-11-30.log:16`: `2026-11-30T02:00:29Z WARN  dedupe  id=TX-101286 dropped: duplicate id`
     (rows were dropped as duplicates during the run; 374 such lines)
2. The run itself finished without a fatal error.
   - `logs/ingest-2026-11-30.log:2770`: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
     (the job exited normally, so the loss is silent)

## Hypotheses

- The bank reuses transaction ids across batches, so distinct transactions
  collide in `seen[id]`. Test: key the dedupe on id and date (or the whole row)
  and compare the total.

## Open questions

- How many of the 374 duplicate drops were real re-sends?

## Where to look first

- `lib/dedupe.awk`: where rows are discarded.

## Not examined

- `logs/ingest-2026-11-30.log`: 200 KB; read the dedupe and summary lines only.
