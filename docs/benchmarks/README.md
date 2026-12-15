# Benchmarks

auto's benchmarks measure real agent runs on small bug-fixing repositories, each with a hidden check the agents never see. Every run is kept, and bad results are reported next to good ones.

| Benchmark | The question | Runs |
|---|---|---|
| [KAT](kat/README.md) | Do checked findings ([KAT](../architecture/kat.md)) stop the next agent redoing an investigation, without misleading it more often? | 171, Claude Haiku and Sonnet |
| [Context](context/README.md) | With Opus at its lowest effort and smallest context window, how do one agent, a subagent, an auto chain and a KAT chain use that window? | 72 per round, three rounds (+6 replications), plus 66 on retries and three-link chains, Claude Opus |
| [Work](work/README.md) | On everyday research, code and automation work, does auto make the result better, and does it keep a main agent's context small? Pre-registered, with an equivalence test. | 260, Claude Haiku at its lowest effort |
| [Automation](automation/README.md) | When a batch or a chain breaks partway, what does finishing it cost: `auto resume`, starting over with auto, or a plain Claude Code session? | Pilot only (one run per arm); the full run is pending. Claude Haiku at its lowest effort |

The KAT and context benchmarks were run with every tool loaded, then with each flow's [`tools`](../technical/flow-format.md) narrowed to what its agent needs (2026-12-13). The context benchmark was run a third time with auto 0.3.4's engine fixes, and extended with retries and investigate-review-fix chains on 0.3.5 (2026-12-15). All on Claude Code 2.1.319.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../assets/benchmark-cost-dark.svg">
  <img src="../../assets/benchmark-cost-light.svg" alt="Cost per run, the latest round of each benchmark. Context benchmark: one agent $0.117, subagent $0.231, auto chain $0.277, auto with KAT $0.235. KAT benchmark: fixer alone $0.071, prose findings $0.063, subagent $0.058, KAT findings $0.049." width="820">
</picture>

## What we found

From the [work benchmark](work/README.md), the most recent:

- **auto doesn't make a capable model better at work it already does well, and that is shown, not just not found.** On two research, two code and one automation task, auto's checks, chains and one-agent-per-file runs were equivalent in quality to one agent alone, within ±5 percentage points (every 90% interval within ±2). One low-effort Haiku session got full marks in 48 of 50 runs. auto cost about twice as much.
- **auto keeps the main agent's context small.** A main agent that hands each part of a long job to auto and reads only the report peaked at 22–24k tokens instead of 35–64k, re-read 70–80% fewer tokens, and never had to compact. That is also smaller than with Claude Code subagents. At these sizes, quality was the same either way.

From the context benchmark's third run (2026-12-15, auto 0.3.4):

- **A KAT chain now costs what a subagent costs.** After fixes in auto's engine, the KAT chain cost $0.235 a run against $0.231 for Claude Code's subagent, down from $0.288, and passed all 18 runs. Most of the gap had been one task where auto's guidance led the investigator to read a whole log; the rest was each link writing the same tool definitions to the prompt cache again. Cache writes, not re-reads, are what make a chain cost more.

- **A retry that continues its conversation is cheaper and doesn't undo its own work.** With an acceptance check that failed the first attempt, retries that continued the conversation passed 15 of 15 runs at 38% less than retries that started over, which passed 13 of 15: both failures were a fresh retry that broke what the previous attempt had fixed. Passing a KAT packet on past a reviewer that made its own packet added 4% and changed nothing: 18 of 18 either way.

From the earlier benchmarks:

- **Narrow tools are the cheapest win.** Each tool's description is in the agent's context on every turn. With only the tools each flow needs, every Claude Code agent started about 13k tokens lighter (22k → 9k), and the cost per run fell 21–49% across the main arms. Refused tool calls in the context benchmark fell from 163 to 48, and no arm passed less.
- **For a small job, one agent alone is cheapest.** In the context benchmark one agent cost $0.11 a run. Every split (subagent, chain) costs more turns and money. No agent came near its context window: the peak was 36.8k tokens of 100k, with no compactions.
- **KAT findings cut what the next agent reads.** In the KAT benchmark the fixing agent read 40k tokens with KAT findings, against 74k alone and 55k with a prose findings file. With narrow tools, the KAT chain was the cheapest of the four ways, 31% less than one agent alone.
- **KAT kept the fixer on the task.** On the one long task, with three faults in one report, the KAT chain passed 5 of 6 runs, against 1 of 6 for a prose chain (first run, every tool loaded). Prose findings named the missed fault as an aside; KAT findings named it as a hypothesis with a place to look. One task, so a lead, not proof.
- **A confident wrong claim travels further inside a packet.** A planted wrong claim, backed by a real quote, misled a cheap fixer once in 9 KAT runs, and never a strong one.

## What it means for you

| Your job | Do this |
|---|---|
| Any flow | Set `tools` to the least its agent needs. |
| A small job one agent can do | One flow. Don't split it. |
| Investigate, then act, when the evidence is expensive to find | A chain with `"kat": true` on the investigating link, and a fixer strong enough to check what it's told. |
| Work that crosses sessions, agents or hours | A chain or a handover: the findings are checked again when they arrive. |
| Many files | `--each`: a fresh, small context per file. |

## What these benchmarks can't tell you

The tasks are small and within reach of one model, so they can't show much difference in success rate. Only Claude models ran, because only Claude Code was signed in on the benchmark machine. Three runs per arm on a task is a lead, not a statistic. Each benchmark's README lists its own limits.

## Run them yourself

Each benchmark folder has its tasks, flows, harness (`run.sh`, POSIX sh and `jq`), and every run's results: [KAT](kat/README.md#run-it-yourself) · [Context](context/README.md#run-it-yourself).
