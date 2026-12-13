# Findings

**Summary:** The cause is a timezone bug, not rounding. `day_window` reads the store's UTC offset and never uses it, so every store's "day" is the UTC day. Only LON (offset 0) comes out right. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4-8` computes the offset and then ignores it:
   - `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `  : "${offset:=0}"`
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
   
   The window is always [UTC midnight, +86400), whatever the store.
2. `bin/report.sh:2` says `# Total sales for one store and one day (the day given as its UTC midnight).` `README.md:4` says `A store's day runs from its local midnight to the next one`. The code does not do what the README says.
3. `data/stores.tsv:1-3` holds the offsets in seconds: `SYD	39600`, `LON	0`, `NYC	-18000`. SYD is UTC+11 and NYC is UTC-5, so only these two are wrong. A missing store silently gets offset 0 (`: "${offset:=0}"`).
4. I reproduced it for SYD on 2026-12-03. UTC midnight is 1796256000, which equals 20790*86400.
   - `sh bin/report.sh SYD 1796256000` printed `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`.
   - With the window shifted by the offset (start = 1796256000 - 39600, end = start + 86400), awk over `data/sales.tsv` gives 48 rows summing to 2192.90.
   - The UTC-day window also matches 48 rows summing to 2106.81. Different rows fall in each window, so the totals differ.
   - The gap is about 86 in this data. That may be less than the report's "far below", so confirm which figure the till shows.
5. The rounding worry is a red herring, at least in `lib/sum.sh:2-5`.
   - `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   - `  awk '{ s += $1 } END { printf "%.2f\n", s }'`
   - `logs/report.log` has many `WARN  sum     float drift 0.000477 in partial (rounded at end)` lines. The drift values I saw are below 0.001, so they cannot explain a gap of tens or hundreds.
6. `logs/report.log` is 2404 lines. I read only lines 1-742. It is mostly `etl row=... ok`, `sum partial=...` and `report ... rendering page` noise. I saw nothing about the window or timezones.

## Hypotheses
- **Cause (high confidence, reproduced):** the offset is dropped in `day_window`. Proposed fix: `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`.
  - Local midnight in UTC terms is UTC midnight minus the offset. For SYD that is the previous day 13:00 UTC; for NYC it is 05:00 UTC.
  - To test, run `sh bin/report.sh SYD 1796256000` and expect 2192.90. Check that LON still gives the same total as now. Check NYC the same way.
  - `$offset` may be empty or unset if the store is unknown. `:=0` already covers that, and `set -u` is on in `bin/report.sh`.
- **Rounding:** a float-drift effect in `lib/sum.sh` of under 0.001 per partial is plausible but cannot explain the reported gap. If finance wants it hardened, summing in integer cents would do it. That is a separate, optional change.

## Open questions
- What does Sydney's till show for 2026-12-03? Does it equal 2192.90? I could not check this.
- Is the caller expected to pass the UTC midnight of the store's local date, as `bin/report.sh:2` says? For SYD, local 2026-12-03 starts at 2026-12-02 13:00 UTC. A caller might instead pass the UTC midnight of the previous day, so the date convention is ambiguous. Keep the interface as it is unless told otherwise.
- Does any caller outside the repo parse the stderr `window ...` line?

## Where to look first
- `lib/window.sh:3-9`: the fix goes here.
- `bin/report.sh:9-12`: the consumer of the window, which uses `$1 >= a && $1 < b`. This half-open interval is correct and needs no change.
- `data/stores.tsv`: confirm the offsets, and note there is no DST handling. 2026-12-03 is summer in SYD, so +39600 is right for that date.

## Not examined
- `logs/report.log` lines 743-2404: the part I read was noise, so I didn't read the rest.
- Rows of `data/sales.tsv` beyond the aggregate counts. I did not check for duplicates, malformed amounts or boundary timestamps.
- DST or historical offsets: `stores.tsv` has one fixed offset per store.
- `.git` history: there is only one commit.
