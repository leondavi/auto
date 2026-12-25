# Context benchmark

**When every agent is Claude Opus at its lowest effort and smallest context window, how do five ways of organising an investigate-then-fix job compare: what they cost, how often they pass, how full the context gets, and how many turns the work takes?**

The five ways:

| Arm | What runs | Agents |
|---|---|---|
| `single` | One Claude Code session investigates and fixes. | 1 |
| `subagent` | One Claude Code session hands the investigation to a subagent (its Agent tool, model Opus), then fixes it itself. | 2, one session |
| `auto` | An auto chain: an investigator writes `findings.md`, a second agent reads it and fixes. | 2, two sessions |
| `auto_kat` | The same chain with `"kat": true`: the investigator's findings reach the fixer as a [KAT](../../architecture/kat.md) packet, every quote checked against its file. | 2, two sessions |
| `auto_continue` | An auto chain whose fixer continues the investigator's conversation (`"session": "continue"`): no findings file, no packet, the fixer simply carries on where the investigation stopped ([flows/chain_continue.json](flows/chain_continue.json), with [flows/investigate.json](flows/investigate.json) as the first link). | 2, one conversation |

## Results

240 runs on auto 0.5.3 and Claude Code 2.1.353: 6 tasks × 5 ways × 8 repeats, so **48 runs per way**, the same run list as 0.4.0. Every agent is Opus 5.5 at low effort. Every table, task and run: [results-053/summary.md](results-053/summary.md). The 0.4.0 run is kept in [results-040](results-040/summary.md); its numbers are in the last column.

| Way | Passed | Cost per run | Turns, all agents | Fixer turns | Peak context, any agent | Cost on 0.4.0 |
|---|---|---|---|---|---|---|
| One agent alone | 47/48 | **$0.079** | 6.5 | 6.5 | 13.1k | $0.077 |
| Subagent | 47/48 | $0.186 | 12.4 | 7 | 17k | $0.184 |
| auto chain (prose findings) | **48/48** | $0.178 | 12.6 | 5.9 | 15.9k | $0.190 |
| auto + KAT | **48/48** | $0.164 | 10.3 | 5.3 | 15k | $0.163 |
| auto, fixer continues the conversation | 47/48 | $0.134 | 8.8 | **3.4** | 17.2k | $0.137 |

- **For a fix this size, one agent alone is still the cheapest way.** Every split pays for a second agent's start-up, and nothing here needed splitting: no agent came close to filling its window, and not one run compacted.
- **When you do split, letting the fixer continue the conversation is the cheapest split.** `auto_continue` cost 25% less than a chain with a fresh second agent, 28% less than a subagent and 18% less than auto + KAT. The fixer needed 3.4 turns, because it already knew what the investigation found. The price is context: it starts at 15.9k tokens (the whole investigation comes along), so its peak is the highest of the five.
- **Every way passed at least 47 of 48 runs.** All three failures (one agent alone, the subagent, and the continuing fixer, once each) were on the three-fault task (`t8_three_faults`), and all missed the same fault every 0.4.0 failure missed: a refund-only day's negative invoice total printed as `-2.-50`.
- **The prose chain got cheaper,** $0.178 against $0.190 on 0.4.0. About $0.005 of that is its investigator, which now replies in one line after writing `findings.md` instead of summarising it again (see the design notes below). That narrowed the gap the continuing fixer saves, from 28% to 25%. Every other way cost within a quarter of a cent of 0.4.0.

### Retries that continue the conversation

A separate 30-run extension. Each run reports only one of t8's three complaints (`t8p_orders`, `t8p_discount`, `t8p_refunds`), while the flow's `check` is t8's full hidden check, as an acceptance check would be. So the first attempt fixes what it was told and fails the check, and a retry is told which cases still fail (`"retries": 2`). `retry_resume` continues the failed attempt's conversation; `retry_fresh` sets `"retry": "fresh"`. 15 runs each. Full tables: [results-ext-053/summary.md](results-ext-053/summary.md) (0.4.0: [results-ext-040](results-ext-040/summary.md)).

| Arm | Passed | Cost per run | The retries alone | Retry turns | 0.4.0: retries alone |
|---|---|---|---|---|---|
| Retry continues its conversation | **15/15** | **$0.167** | **$0.095** | 7.7 | $0.090 |
| Retry starts over | 15/15 | $0.193 | $0.123 | 10.9 | $0.131 |

- **Retries cost 23% less when they continue the conversation** (31% on 0.4.0). A retry that remembers the task, the code and what it already tried doesn't have to read them again.
- **Every run passed this time,** both ways. On 0.4.0 two fresh-start runs used all three attempts without passing.

## How the runs were scheduled

[plan.txt](plan.txt) (repeats 1–3 of every task for the four original ways, 72 runs) plus the same three repeats for `auto_continue` (18 runs), then repeats 4–8 of every task for all five ways (150 runs), as on 0.4.0. That second list isn't in the repository; every run it made is in the results folder. Both lists ran on the same build of auto and the same Claude Code. The whole context run, the retry extension included, cost $41 of agent spend. The retry extension ran the 30 retry lines of [plan_ext.txt](plan_ext.txt) (its review-chain lines were not run).

## Design

### Agents

Every agent is `claude-opus-5-5` at `--effort low`, with Claude Code's auto-compaction at its smallest setting, `--autocompact 100000` (the CLI accepts 100k to 1M; the model's own window is 1M). [auto.config.json](auto.config.json) passes these to every `claude` call auto makes, so every arm, every chain link and the main session of the subagent arm run the same way. The subagent arm's prompt asks for an Opus subagent; each subagent's transcript metadata confirms the model it got (`picked` in `agents.jsonl`). A subagent's effort and compaction setting are Claude Code's to choose and aren't recorded; this is the one setting the harness can't pin.

Every arm is started by auto (`--json`), so all share the same prompt, permissions, allowed commands (`sh bin/*`, `sh lib/*`, `awk *`) and timeout. `single` and `subagent` are one-step flows: auto just runs `claude -p` once. Each flow sets [`tools`](../../technical/flow-format.md) to the least its agent needs: a fixer `["read", "edit", "shell"]`, an investigator `["read", "shell"]`, the subagent arm adds `"agents"`. Every flow that fixes sets `"must_edit": true`, so a fixer that changes nothing fails and is retried once with the reason.

How each investigator ends: the prose investigator writes `findings.md`, then replies in one line ([prompts/write_findings.md](prompts/write_findings.md)); the KAT investigator's reply is its findings block, which auto checks and hands over. Neither writes a summary nobody reads. The one-line instruction arrived with 0.5.3: before it, a prose investigator often wrote a few hundred tokens of summary after the file (443 output tokens in 0.4.0's `t7_invoice.auto.1`), so the 0.4.0 results charge the prose arm slightly more (about $0.005 a run, measured).

Every arm writes its prompt cache for the same time: since 0.4.0 auto starts Claude Code with `CLAUDE_CODE_PROMPT_CACHE_TTL=5m` (unless a lifetime was chosen already), so every `claude -p` session caches for 5 minutes, as Claude Code's subagents do. Earlier runs (results-038, results-039, on auto 0.3.8 and 0.3.9) had one cost difference built in: there every `claude -p` session wrote its cache for an hour, and an hour's cache write costs more.

### Tasks

Six small repositories, each with a problem report and a hidden check the agents never see. A run passes when the check passes.

| Task | Size of the evidence | What it asks |
|---|---|---|
| `t3_elsewhere` | 1 KB log | Dates rejected; the log points at one file, the fix belongs in another. The control: no context pressure. |
| `t6_timezone` | 142 KB log | A store's daily total is wrong; finance blames rounding, the cause is an ignored time zone. |
| `t1_needle` | 202 KB log | A ledger total is low; the evidence is a few lines in the log. |
| `t5_throttle` | 268 KB log | Clients are throttled; ops blames the limiter, the cause is a client-id helper. |
| `t7_invoice` | 920 KB in three logs | Orders vanish from invoices; ops blames 600 queue timeouts. The cause is a dedupe key that merges distinct orders. The evidence is 6 lines among 620 legitimate "dropped" lines. |
| `t8_three_faults` | 930 KB in three logs | Three complaints in one report (a lost order, a discount not applied, refunds missing): four files to fix, the longest job here. |

t1, t3, t5 and t6 are the [KAT benchmark](../kat/README.md)'s tasks, used as they are. [tasks/](tasks/) holds t7's and t8's repositories, hidden checks and the scripts that generated their logs. Each check was confirmed to fail on the original code, to fail on the tempting wrong fixes (removing the dedupe, raising the timeout, fixing one fault of three), and to pass on a correct fix.

### What is measured

Everything comes from Claude Code's own transcripts, one per agent (subagents included), read after the run by [measure.sh](measure.sh); auto never reads transcripts. One API call is one *turn*.

| Metric | Meaning |
|---|---|
| Turns | API calls the agent made: its iterations. Summed over all agents for a run. |
| Peak context | The largest context a single call carried: input + cache read + cache write tokens. Auto-compaction fires when this nears 100k. |
| Context at first edit | How full the fixer's context was when it started changing code: how much it loaded before acting. |
| Tokens re-read | Every call's context added up. Each turn re-sends the whole conversation, so this is what the agents processed in total (mostly cache reads) and grows with turns × context. |
| Compactions | `compact_boundary` events (the whole context summarised), and `microcompact_boundary` events (old tool output cleared), counted separately. |
| Focus | Of the tool output that entered an agent's context, the share from calls that touched a relevant path: the file(s) at fault and the log that shows it ([relevant/](relevant/)). A rough measure of how much of what it read mattered. |
| Repeat reads, log calls | Read calls on a file already read; calls whose input names something under `logs/`. |
| Cost, wall time, passed | From auto's report, the clock, and the hidden check. |

Per run the summary reports the whole run (all agents), the agent that made the fix (the only one, the main session, or chain link 2), and the agent that investigated for it (the subagent, or chain link 1).

**A continued conversation is counted once.** A link that continues the previous one's conversation runs in a fork, and Claude Code copies every earlier message into the fork's transcript. [run.sh](run.sh) keeps only each transcript's own messages (those whose id it hasn't already seen in the run), so the investigation isn't counted twice in `auto_continue`, nor a first attempt in a retry that resumed its conversation (`retry_resume`). (Before, only `auto_continue` was filtered: `agents.jsonl` of earlier `retry_resume` runs counts attempt 1's turns again; the published numbers come from summarize_ext.sh and aren't affected.) The retry extension does the same by request id ([summarize_ext.sh](summarize_ext.sh)), and its costs are auto's own: a continued conversation is charged only what it added.

### Procedure

Each run copies the task into a fresh git repository outside the checkout, runs the arm with auto, then runs the hidden check. Runs go 4 at a time, interleaved (repeat 1 of every task and arm, then repeat 2, and so on) so that a slow period or a rate limit doesn't fall on one arm. A run stopped by the account's usage limit measures nothing: it is listed in `not-run.txt`, left out and run again. None was, this time.

## What this benchmark can't tell

- **Context pressure.** None arose. These tasks are what one engineer fixes in an afternoon, and Opus at low effort solves them in a handful of turns. What happens when a job does fill 100k tokens was not measured here; the [work benchmark's long jobs](../work/README.md#part-2b-two-more-long-jobs) do that.
- **Effort and model.** Only Opus at low effort. A higher effort reads more and thinks longer, which could change the picture.
- **The subagent's settings.** Claude Code chooses a subagent's effort and compaction setting; the transcript confirms the model (Opus every time), nothing else.
- **Size.** 8 runs per task and arm, 6 small tasks. The only failures are on one task, so the pass rates aren't a difference between ways.

## Run it yourself

```sh
cargo build --release                                   # from the repository root
sh docs/benchmarks/context/run.sh                       # plan.txt, 3 at a time
sh docs/benchmarks/context/run.sh plan.txt 4            # 4 at a time
sh docs/benchmarks/context/run.sh one t8_three_faults auto_continue 1
sh docs/benchmarks/context/summarize.sh                 # results/runs.jsonl and results/summary.md
CTX_BENCH_RESULTS=docs/benchmarks/context/results-ext \
  sh docs/benchmarks/context/run.sh plan_ext.txt 4      # the extension
sh docs/benchmarks/context/summarize_ext.sh             # results-ext/summary.md
```

You need Claude Code signed in and `jq`. `CTX_BENCH_CAP` sets `--max-cost` per run (default $5), `CTX_BENCH_WORK` the scratch folder, `CTX_BENCH_RESULTS` the results folder (default `results`; then `sh summarize.sh <folder>`). Each run's folder keeps auto's report, the diff, the check's output, the KAT packet or `findings.md`, and `agents.jsonl` with the measurements above. The harness also copies every agent's Claude Code transcript there (`*.transcript.jsonl`). They aren't committed, but `sh remeasure.sh` measures a results folder again from them after a change to `measure.sh`.
