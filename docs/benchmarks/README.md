# Benchmarks

auto's benchmarks are real agent runs on real tasks. A hidden check, which the agents never see, grades every run. Every run is kept, and bad results are reported next to good ones. All the numbers on this page were measured on **auto 0.3.9** with Claude Code 2.1.319. Every way ran with the same narrow tools: read, edit and shell only (plus subagents for the subagent way; an investigator or reviewer that only reads gets read only), with no skills and no MCP servers loaded (`--tools`, `--strict-mcp-config`, `--disable-slash-commands`).

| Benchmark | The question | Runs on 0.3.9 |
|---|---|---|
| [Work](work/README.md) | On everyday research, code and automation work, does auto make the result better? On a long job of many parts, does it keep the main agent's context small? Pre-registered, with an equivalence test. | 320, Claude Haiku at its lowest effort |
| [Context](context/README.md) | On a bug fix, how do one agent, a Claude Code subagent, an auto chain and a KAT chain compare in cost, passes and context? Does a retry that continues its conversation pay off? | 102, Claude Opus at low effort |
| [KAT](kat/README.md) | Do checked findings ([KAT](../architecture/kat.md)) stop the next agent redoing an investigation, without misleading it more often, even when the code changed in between? | 171, Claude Haiku and Sonnet |
| [Automation](automation/README.md) | When a batch or a chain breaks partway, what does finishing it cost: `auto resume`, starting over with auto, or a plain Claude Code session? | 100, Claude Haiku at its lowest effort |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../assets/benchmark-longjobs-dark.svg">
  <img src="../../assets/benchmark-longjobs-light.svg" alt="Main agent's peak context on a long job, mean of 10 runs. Ten bugs in ten modules: all in one agent 128.9k tokens, subagents 27.3k, auto 25.4k. Twelve contracts against a policy: all in one agent 129.3k, subagents 39.8k, auto 26.9k." width="820">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../assets/benchmark-cost-dark.svg">
  <img src="../../assets/benchmark-cost-light.svg" alt="Cost per run. Bug fixes: one agent $0.105, subagent $0.229, auto chain $0.263, auto with KAT $0.215. Handing off findings: fixer alone $0.053, prose findings $0.059, subagent $0.057, KAT findings $0.047." width="820">
</picture>

## What we found

**Where auto helps**

- **A long job keeps the main agent focused, and the work comes out better.** On two jobs big enough to fill a context (ten bugs in ten modules, twelve contracts against a policy), an agent doing every part itself peaked at about 129k tokens, compacted about twice a run, and got full marks in 12 of 20 runs. Handing each part to auto kept it at 25–27k tokens with full marks in 20 of 20: better than doing it alone, and the same as with subagents, with a smaller main context. On two smaller long jobs (ten logs, ten modules) auto's main agent peaked at 23–26k against 29–42k, and re-read less than a third as much.
- **Broken work resumes instead of restarting.** When a 12-file batch stopped at a cost cap, or a three-link chain broke at its last link, `auto resume` got back to all-pass for a third to a fifth of the cost of starting over, faster than any other way, and cheaper than an agent redoing the work.
- **A retry continues where it left off.** With a check that failed the first attempt, retries that continued the conversation cost 28% less than retries that started over ($0.113 against $0.157 a run, 7.4 turns against 11); 14 of 15 and 15 of 15 passed.
- **Checked findings save the next agent reading.** With KAT findings the fixer read 41k tokens, against 64k working alone, and the chain was the cheapest way ($0.047 a run). When the code changed before the fixer started, every run still passed, reading 49k against 54k with a prose findings file.
- **Of the ways that split a bug fix, auto + KAT was the cheapest** ($0.215 a run, against $0.229 for a subagent), with the fewest turns and the smallest peak context. The auto chain without KAT passed all 18 runs.

**Where it doesn't**

- **Work one agent already does well doesn't get better.** On five everyday tasks (research, code, automation), auto's checks, chains and one-agent-per-file runs were equivalent in quality to one agent alone, within ±5 points (every 90% interval within 1.4). auto cost about twice as much.
- **A small job is cheapest with one agent.** One agent fixed a bug for $0.105 a run. Every split costs a second agent's start-up.
- **Subagents were a little cheaper on long jobs** ($0.008 a run), while keeping a bigger main context.

## What it means for you

| Your job | Do this |
|---|---|
| A small job one agent can do | Ask your agent, or one flow. Don't split it. |
| A long job of many parts | Hand each part to auto (`--each`, or a chain), and read the reports. |
| Work that must pass a check | Give the flow a `check` and `retries`: a retry continues the conversation. |
| A run that broke partway | `auto resume <id>`. |
| Investigate, then act, when the evidence is expensive to find | A chain with `"kat": true` on the investigating link, and a fixer strong enough to check what it's told. |
| Any flow | Set `tools` to the least its agent needs. |

## What these benchmarks can't tell you

- **Only Claude models ran,** because only Claude Code is signed in on the benchmark machine. Using a different agent for each step is untested.
- **Running in CI, run history and the dashboard** are features, not benchmarked.
- **The tasks are within reach of one model,** so they show little difference in success rate, except on the long jobs that fill a context.
- **A few runs per task is a lead, not a statistic.** Each benchmark's README lists its own limits, and its earlier rounds.

## Run them yourself

Each benchmark folder has its tasks, flows, harness (`run.sh`, POSIX sh and `jq`) and every run's results: [Work](work/README.md#run-it-yourself) · [Context](context/README.md) · [KAT](kat/README.md) · [Automation](automation/README.md#run-it-yourself).
