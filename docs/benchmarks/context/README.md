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

240 runs: 6 tasks × 5 ways × 8 repeats, so **48 runs per way**. Every agent is Opus 5.5 at low effort, on auto 0.4.0 and Claude Code 2.1.319. Every table, task and run: [results-040/summary.md](results-040/summary.md).

| Way | Passed | Cost per run | Turns, all agents | Fixer turns | Peak context, any agent |
|---|---|---|---|---|---|
| One agent alone | 46/48 | **$0.077** | 6.5 | 6.5 | 12.6k |
| Subagent | 47/48 | $0.184 | 12.1 | 6.5 | 16.2k |
| auto chain (prose findings) | **48/48** | $0.190 | 12.7 | 6.2 | 15.7k |
| auto + KAT | **48/48** | $0.163 | 10.8 | 5.3 | 14.2k |
| auto, fixer continues the conversation | 47/48 | $0.137 | 9.3 | **3.8** | 17.1k |

- **For a fix this size, one agent alone is still the cheapest way.** Every split pays for a second agent's start-up, and nothing here needed splitting: no agent came close to filling its window, and not one run compacted.
- **When you do split, letting the fixer continue the conversation is the cheapest split.** `auto_continue` cost 28% less than a chain with a fresh second agent, 26% less than a subagent and 16% less than auto + KAT. The fixer needed 3.8 turns, because it already knew what the investigation found. The price is context: it starts at 15.5k tokens (the whole investigation comes along), so its peak is the highest of the five.
- **Both chains that hand over findings passed all 48 runs.** auto + KAT did it with fewer turns, a smaller peak and less money than the prose chain.
- **Every failure was on the three-fault task** (`t8_three_faults`): one agent alone 2, the subagent 1, `auto_continue` 1. All four missed the same fault: a refund-only day's negative invoice total printed as `-2.-50`.

### Retries that continue the conversation

A separate 30-run extension. Each run reports only one of t8's three complaints (`t8p_orders`, `t8p_discount`, `t8p_refunds`), while the flow's `check` is t8's full hidden check, as an acceptance check would be. So the first attempt fixes what it was told and fails the check, and a retry is told which cases still fail (`"retries": 2`). `retry_resume` continues the failed attempt's conversation; `retry_fresh` sets `"retry": "fresh"`. 15 runs each. Full tables: [results-ext-040/summary.md](results-ext-040/summary.md).

| Arm | Passed | Cost per run | The retries alone | Retry turns |
|---|---|---|---|---|
| Retry continues its conversation | **15/15** | **$0.168** | **$0.090** | 6.9 |
| Retry starts over | 13/15 | $0.202 | $0.131 | 11.6 |

- **Retries cost 31% less when they continue the conversation.** A retry that remembers the task, the code and what it already tried doesn't have to read them again.
- **Both failures started over twice.** Each used all three attempts without passing; no run that continued its conversation needed a third.

## How the runs were scheduled

The run repeated last round's run list ([plan.txt](plan.txt): repeats 1–3 of every task for the four original ways), plus the same three repeats for `auto_continue`. Then all five ways ran repeats 4–8 of every task, which is why each way has 48 runs. The retry extension ran the 30 retry lines of [plan_ext.txt](plan_ext.txt) (its review-chain lines were not run). The extra repeats' plans aren't in the repository; every run they made is in the results folders.

## Design

### Agents

Every agent is `claude-opus-5-5` at `--effort low`, with Claude Code's auto-compaction at its smallest setting, `--autocompact 100000` (the CLI accepts 100k to 1M; the model's own window is 1M). [auto.config.json](auto.config.json) passes these to every `claude` call auto makes, so every arm, every chain link and the main session of the subagent arm run the same way. The subagent arm's prompt asks for an Opus subagent; each subagent's transcript metadata confirms the model it got (`picked` in `agents.jsonl`). A subagent's effort and compaction setting are Claude Code's to choose and aren't recorded; this is the one setting the harness can't pin.

Every arm is started by auto (`--json`), so all share the same prompt, permissions, allowed commands (`sh bin/*`, `sh lib/*`, `awk *`) and timeout. `single` and `subagent` are one-step flows: auto just runs `claude -p` once. Each flow sets [`tools`](../../technical/flow-format.md) to the least its agent needs: a fixer `["read", "edit", "shell"]`, an investigator `["read", "shell"]`, the subagent arm adds `"agents"`. Every flow that fixes sets `"must_edit": true`, so a fixer that changes nothing fails and is retried once with the reason.

How each investigator ends: the prose investigator writes `findings.md`, then replies in one line ([prompts/write_findings.md](prompts/write_findings.md)); the KAT investigator's reply is its findings block, which auto checks and hands over. Neither writes a summary nobody reads. The prompt's one-line instruction was added after the published results: before it, a prose investigator often wrote a few hundred tokens of summary after the file (443 output tokens in `t7_invoice.auto.1`), so those results charge the prose arms slightly more (about $0.006–0.009 a run).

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
